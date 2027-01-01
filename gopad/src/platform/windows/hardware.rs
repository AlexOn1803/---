//! Керування приставкою для Пульта. Усе повільне – в окремому потоці.
//!
//! Живлення й вентилятор: WMI-класи Lenovo, звірено з Handheld Companion, Handheld Daemon і драйвером
//! ядра Linux (lenovo-wmi-gamezone, lenovo-wmi-other). Контролер: команди драйвера hid-lenovo-go-s.
use super::*;
use crate::panel::{Cmd, Fan, Hw, Power, CUSTOM, PERFORMANCE, BALANCED};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::OnceLock;
use windows::core::{w, BSTR, PCWSTR};
use windows::Devices::Radios::{Radio, RadioKind, RadioState};
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1};
use windows::Win32::Media::Audio::{eMultimedia, eRender, Endpoints::IAudioEndpointVolume, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::System::Com::*;
use windows::Win32::System::Variant::{VARIANT, VARIANT_0_0, VT_ARRAY, VT_BSTR, VT_I2, VT_I4, VT_UI1, VT_UI2, VT_UI4};
use windows::Win32::System::Wmi::*;
use windows_sys::Win32::System::Performance::*;
use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

enum Msg { Do(Cmd), Show, Hide, Watch(bool), Gyro, Reapply(Power) }

static TX: OnceLock<Mutex<Sender<Msg>>> = OnceLock::new();
static HW: Mutex<Option<Hw>> = Mutex::new(None);
/// Скільки команд ще не виконано: поки вони є, прочитане вже застаріло.
static PENDING: AtomicU32 = AtomicU32::new(0);

fn post(m: Msg) { if let Some(t) = TX.get() { let _ = t.lock().unwrap().send(m); } }

pub fn snapshot() -> Hw { HW.lock().unwrap().clone().unwrap_or_default() }
pub fn show(on: bool) { post(if on { Msg::Show } else { Msg::Hide }) }

/// Рядок поверх гри потребує навантаження й тоді, коли меню сховане.
pub fn watch(on: bool) { post(Msg::Watch(on)); }

/// Вмикає датчик обертів, якщо він вимкнений.
pub fn enable_gyro() { post(Msg::Gyro); }

pub fn send(c: Cmd) {
    PENDING.fetch_add(1, Ordering::SeqCst);
    if let Some(h) = HW.lock().unwrap().as_mut() { h.assume(&c); }
    post(Msg::Do(c));
}

/// Повертає вибрані вати й вентилятор: прошивка скидає їх після сну та зміни живлення.
pub fn reapply(p: Power) { if p.managed && is_admin() { post(Msg::Reapply(p)); } }

pub fn start(power: Power, charge_limit: Option<bool>) {
    let (tx, rx) = channel();
    let _ = TX.set(Mutex::new(tx));
    let first = Hw { legion: is_legion_go_s(), admin: is_admin(), ..Default::default() };
    #[cfg(debug_assertions)]
    let first = if std::env::var_os("GOPAD_DEMO_HW").is_some() { crate::panel::demo() } else { first };
    *HW.lock().unwrap() = Some(first);
    #[cfg(debug_assertions)]
    if std::env::var_os("GOPAD_DEMO_HW").is_some() { return; }
    reapply(power);
    // Прошивка могла забути ліміт після вимкнення.
    if let Some(on) = charge_limit.filter(|_| is_legion_go_s() && is_admin()) { send(Cmd::ChargeLimit(on)); }
    std::thread::spawn(move || {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let mut d = Device::default();
        let mut visible = false;
        let mut watch = false;
        loop {
            let wait = if visible || watch { Duration::from_millis(1000) } else { Duration::from_secs(3600) };
            let mut queue = match rx.recv_timeout(wait) {
                Ok(m) => vec![m],
                Err(RecvTimeoutError::Timeout) => vec![],
                Err(RecvTimeoutError::Disconnected) => return,
            };
            queue.extend(rx.try_iter());
            for (i, m) in queue.iter().enumerate() {
                match m {
                    Msg::Show => { visible = true; d = Device { vibration: d.vibration, ..Device::open(d.power.take()) }; }
                    Msg::Hide => { visible = false; d = Device { power: d.power.take(), vibration: d.vibration, gpu: d.gpu.take(), wmi: d.wmi.take(), cpu: d.cpu, ..Default::default() }; if !watch { d.gpu = None; d.wmi = None; } }
                    Msg::Watch(on) => { watch = *on; if watch && d.gpu.is_none() { d.gpu = Gpu::open(); d.cpu = cpu_times(); } }
                    Msg::Gyro => {
                        let own = d.pad.is_none();
                        if own { d.pad = config_pad(); }
                        // 7 – сам датчик, 5 – його дані для Windows.
                        for what in [0x07, 0x05] { if d.pad_get(0x03, what) == Some(0) { let _ = d.pad_set(&[0x04, what, 1]); } }
                        if own { d.pad = None; }
                    }
                    Msg::Reapply(p) => { d.power = None; let r = d.set_power(p); d.note(r); d.power = Some(p.clone()); }
                    Msg::Do(c) => {
                        // Повзунок шле багато значень: важливе лише останнє.
                        let newer = queue[i + 1..].iter()
                            .any(|n| matches!(n, Msg::Do(n) if std::mem::discriminant(n) == std::mem::discriminant(c)));
                        if !newer || matches!(c, Cmd::Mute | Cmd::AppMute(..)) { d.run(c); }
                        PENDING.fetch_sub(1, Ordering::SeqCst);
                    }
                }
            }
            if visible {
                let hw = d.read();
                let mut now = HW.lock().unwrap();
                if PENDING.load(Ordering::SeqCst) == 0 { *now = Some(hw); }
            } else if watch {
                let mut hw = snapshot();
                d.load(&mut hw);
                let mut now = HW.lock().unwrap();
                if PENDING.load(Ordering::SeqCst) == 0 { *now = Some(hw); }
            }
        }
    });
}

fn is_legion_go_s() -> bool {
    let mut b = [0u16; 64];
    let mut n = size_of_val(&b) as u32;
    let r = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, wide(r"HARDWARE\DESCRIPTION\System\BIOS").as_ptr(),
        wide("SystemProductName").as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), b.as_mut_ptr() as _, &mut n) };
    r == 0 && ["83L3", "83N6", "83Q2", "83Q3"].iter().any(|m| from_wide(&b).starts_with(m))
}

pub type Res<T> = Result<T, String>;
pub fn text(e: windows::core::Error) -> String { format!("{} ({:08X})", e.message(), e.code().0) }

#[derive(Clone, Default)]
struct PadState { light: Option<u8>, touchpad: Option<bool>, sleep: Option<u8> }

#[derive(Default)]
struct Device {
    wmi: Option<Wmi>,
    volume: Option<IAudioEndpointVolume>,
    radios: Vec<Radio>,
    pad: Option<hidapi::HidDevice>,
    gpu: Option<Gpu>,
    rsr: Option<radeon::Rsr>,
    cpu: Option<(u64, u64)>,
    /// Прочитані налаштування контролера: щосекунди його не питаємо.
    pad_state: Option<PadState>,
    vibration: Option<bool>,
    /// Що ми востаннє надіслали залізу.
    power: Option<Power>,
    error: Option<String>,
}

impl Device {
    fn open(power: Option<Power>) -> Device {
        Device {
            wmi: Wmi::connect().ok(),
            volume: volume().ok(),
            radios: radios().unwrap_or_default(),
            pad: config_pad(),
            gpu: Gpu::open(),
            rsr: radeon::Rsr::open(),
            cpu: cpu_times(),
            power,
            ..Default::default()
        }
    }

    fn note(&mut self, r: Res<()>) { self.error = r.err(); }

    fn run(&mut self, c: &Cmd) {
        let r = match c {
            Cmd::Power(p) => { let r = self.set_power(p); self.power = Some(p.clone()); r }
            Cmd::Brightness(v) => self.wmi().and_then(|w| w.call("WmiMonitorBrightnessMethods", "WmiSetBrightness",
                &[("Timeout", Arg::U32(0)), ("Brightness", Arg::U8(*v))])).map(|_| ()),
            Cmd::Volume(v) => self.audio(|a| unsafe {
                a.SetMute(false, std::ptr::null())?;
                a.SetMasterVolumeLevelScalar(*v as f32 / 100.0, std::ptr::null())
            }),
            Cmd::Mute => self.audio(|a| unsafe { a.SetMute(!a.GetMute()?.as_bool(), std::ptr::null()) }),
            Cmd::AppVolume(id, v) => mixer::set(*id, Some(*v), false),
            Cmd::AppMute(id, on) => mixer::set(*id, None, *on),
            Cmd::Bluetooth(on) => self.set_radio(RadioKind::Bluetooth, *on),
            Cmd::Wifi(on) => self.set_radio(RadioKind::WiFi, *on),
            Cmd::Size(w, h) => set_display(|m| (m.dmPelsWidth, m.dmPelsHeight) == (*w, *h)),
            Cmd::Rate(r) => { let (now, _) = current_display(); set_display(|m| size(m) == now && m.dmDisplayFrequency == *r) }
            Cmd::Light(0) => self.pad_set(&[0x04, 0x06, 0]),
            Cmd::Light(n) => self.pad_set(&[0x04, 0x06, 1]).and_then(|_| self.pad_set(&[0x10, 0x02, *n])),
            Cmd::Touchpad(on) => self.pad_set(&[0x04, 0x08, *on as u8]),
            Cmd::TouchVibration(on) => { self.vibration = Some(*on); self.pad_set(&[0x08, 0x03, *on as u8]) }
            Cmd::ChargeLimit(on) => self.wmi().and_then(|w| charge_limit(w, *on)),
            Cmd::Rsr(on) => self.rsr.as_ref().ok_or("Super Resolution недоступна".into()).and_then(|r| r.set(*on)),
            Cmd::Sleep(min) => self.pad_set(&[0x04, 0x04, *min]),
        };
        if matches!(c, Cmd::Light(_) | Cmd::Touchpad(_) | Cmd::Sleep(_)) { self.pad_state = None; }
        self.note(r);
    }

    fn read(&mut self) -> Hw {
        let mut h = Hw { ready: true, legion: is_legion_go_s(), admin: is_admin(), error: self.error.clone(), ..Default::default() };
        self.load(&mut h);
        if h.legion && h.admin { 
            // Драйвер Lenovo знає точніше; WMI на Go S може повідомляти не те.
            h.charge_limit = energy(0xFF).ok().map(|v| v & CONSERVATION != 0)
                .or_else(|| self.wmi().ok().and_then(|w| w.feature(CHARGE_LIMIT).ok()).map(|v| v == 1));
            h.charge_info.clone_from(&CHARGE_INFO.lock().unwrap());
        }
        h.rsr = self.rsr.as_ref().and_then(|r| r.enabled());
        h.brightness = self.wmi().ok().and_then(|w| w.property("WmiMonitorBrightness", "CurrentBrightness")).map(|v| v.min(100) as u8);
        if let Some(a) = &self.volume {
            unsafe {
                h.volume = a.GetMasterVolumeLevelScalar().ok().map(|v| (v * 100.0).round() as u8);
                h.muted = a.GetMute().is_ok_and(|m| m.as_bool());
            }
        }
        let radio = |k| self.radios.iter().find(|r| r.Kind() == Ok(k)).and_then(|r| r.State().ok()).map(|s| s == RadioState::On);
        h.sounds = mixer::read();
        h.bluetooth = radio(RadioKind::Bluetooth);
        h.wifi = radio(RadioKind::WiFi);

        let (now, rate) = current_display();
        let all = displays();
        (h.sizes, h.rates) = display_choices(&all.iter().map(|m| (size(m), m.dmDisplayFrequency)).collect::<Vec<_>>(), now);
        (h.size, h.rate) = (now, rate);

        let pad = self.pad_state.take().unwrap_or_else(|| PadState {
            light: match self.pad_get(0x03, 0x06) { Some(0) => Some(0), Some(_) => self.pad_get(0x0F, 0x02), None => None },
            touchpad: self.pad_get(0x03, 0x08).map(|v| v != 0),
            sleep: self.pad_get(0x03, 0x04),
        });
        (h.light, h.touchpad, h.sleep) = (pad.light, pad.touchpad, pad.sleep);
        h.touch_vibration = self.vibration;
        self.pad_state = Some(pad);
        h
    }

    /// Навантаження, живлення й температура: змінюються постійно.
    fn load(&mut self, h: &mut Hw) {
        let mut p: SYSTEM_POWER_STATUS = unsafe { std::mem::zeroed() };
        unsafe { GetSystemPowerStatus(&mut p) };
        h.ac = p.ACLineStatus != 0;
        h.charging = p.BatteryFlag != 255 && p.BatteryFlag & 8 != 0;
        h.battery = (p.BatteryLifePercent <= 100).then_some(p.BatteryLifePercent);
        h.left = (!h.ac && p.BatteryLifeTime != u32::MAX).then_some(p.BatteryLifeTime / 60);

        let now = cpu_times();
        if let (Some(a), Some(b)) = (self.cpu, now) {
            let total = b.1.saturating_sub(a.1);
            if total > 0 { h.cpu = Some(1.0 - b.0.saturating_sub(a.0) as f32 / total as f32); }
        }
        self.cpu = now;
        let mut m: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
        m.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
        if unsafe { GlobalMemoryStatusEx(&mut m) } != 0 { h.ram = Some(m.dwMemoryLoad as f32 / 100.0); }
        if let Some((gpu, vram)) = self.gpu.as_ref().and_then(Gpu::read) { h.gpu = Some(gpu); h.vram = vram; }

        if h.legion && h.admin {
            if let Ok(w) = self.wmi() {
                h.temp = w.feature(CPU_TEMP).ok().filter(|t| (1..150).contains(t));
                h.fan_rpm = w.feature(FAN_RPM).ok().filter(|r| *r < 20_000);
                h.mode = w.call("LENOVO_GAMEZONE_DATA", "GetSmartFanMode", &[]).ok().flatten().filter(|m| *m != 0);
                if h.mode == Some(CUSTOM) {
                    let v: Vec<u32> = WATTS.iter().filter_map(|id| w.feature(*id).ok()).filter(|v| *v > 0).collect();
                    h.watts = v.try_into().ok();
                }
            }
        }
    }

    fn wmi(&mut self) -> Res<&Wmi> {
        if self.wmi.is_none() { self.wmi = Some(Wmi::connect()?); }
        Ok(self.wmi.as_ref().unwrap())
    }

    // ---------- живлення ----------

    fn set_power(&mut self, wanted: &Power) -> Res<()> {
        if !is_legion_go_s() { return Err("Це не Legion Go S".into()); }
        let p = wanted.safe(on_ac());
        let old = self.power.as_ref().map(|o| o.safe(on_ac()));
        let w = self.wmi()?;
        let mode = |m: u32| -> Res<()> {
            w.call("LENOVO_GAMEZONE_DATA", "SetSmartFanMode", &[("Data", Arg::U32(m))])?;
            std::thread::sleep(Duration::from_millis(150));
            Ok(())
        };
        let mut reset = false;
        if w.call("LENOVO_GAMEZONE_DATA", "GetSmartFanMode", &[])? != Some(p.mode) || old.is_none() {
            mode(p.mode)?;
            reset = true;
        } else if p.fan != Fan::Curve && old.as_ref().is_some_and(|o| o.fan == Fan::Curve) {
            // Заводську криву прошивка повертає під час зміни режиму.
            mode(if p.mode == PERFORMANCE { BALANCED } else { PERFORMANCE })?;
            mode(p.mode)?;
            reset = true;
        }
        if p.mode == CUSTOM && (reset || old.as_ref().is_none_or(|o| o.watts != p.watts)) {
            for (id, v) in WATTS.iter().zip(p.watts) { w.set_feature(*id, v)?; }
        }
        let full = p.fan == Fan::Full;
        if reset || old.as_ref().is_none_or(|o| (o.fan == Fan::Full) != full) { w.set_feature(FULL_FAN, full as u32)?; }
        if p.fan == Fan::Curve && (reset || old.is_none_or(|o| o.fan != Fan::Curve || o.curve != p.curve)) {
            w.call("LENOVO_FAN_METHOD", "Fan_Set_Table", &[("FanTable", Arg::Bytes(fan_table(&p.curve)))])?;
        }
        Ok(())
    }

    // ---------- звук, радіо ----------

    fn audio(&mut self, f: impl FnOnce(&IAudioEndpointVolume) -> windows::core::Result<()>) -> Res<()> {
        // Навушники могли підключити вже після відкриття меню.
        self.volume = volume().ok();
        f(self.volume.as_ref().ok_or("Немає пристрою відтворення")?).map_err(text)
    }

    fn set_radio(&mut self, kind: RadioKind, on: bool) -> Res<()> {
        let r = self.radios.iter().find(|r| r.Kind() == Ok(kind)).ok_or("Пристрій не знайдено")?;
        let _ = Radio::RequestAccessAsync().and_then(|a| a.join());
        let s = r.SetStateAsync(if on { RadioState::On } else { RadioState::Off }).and_then(|a| a.join()).map_err(text)?;
        if s.0 == 1 { Ok(()) } else { Err("Windows не дозволила змінити стан бездротового звʼязку".into()) }
    }

    // ---------- контролер ----------

    /// Надсилає команду й чекає на відповідь із тим самим заголовком.
    fn pad_ask(&self, cmd: &[u8]) -> Option<u8> {
        let dev = self.pad.as_ref()?;
        let mut out = [0u8; 65]; // перший байт – номер звіту
        out[1..=cmd.len()].copy_from_slice(cmd);
        dev.write(&out).ok()?;
        let mut b = [0u8; 64];
        for _ in 0..8 {
            if dev.read_timeout(&mut b, 60).ok()? == 0 { return None; }
            if b[..2] == cmd[..2] { return Some(b[2]); }
        }
        None
    }

    fn pad_get(&self, cmd: u8, what: u8) -> Option<u8> { self.pad_ask(&[cmd, what]) }

    fn pad_set(&self, cmd: &[u8]) -> Res<()> {
        match self.pad_ask(cmd) { Some(0) => Ok(()), _ => Err("Контролер не підтвердив зміну".into()) }
    }
}

const FULL_FAN: u32 = 0x0402_0000;
/// 1 – беречи батарею й зупинятися на 80 %.
const CHARGE_LIMIT: u32 = 0x0301_0001;
/// Біти відповіді драйвера: ліміт заряду й швидка зарядка.
const CONSERVATION: u32 = 1 << 5;
const RAPID: u32 = 1 << 2;
static CHARGE_INFO: Mutex<String> = Mutex::new(String::new());

/// Запит до драйвера живлення Lenovo (ті самі коди, що в ideapad-laptop і Legion Toolkit):
/// 0xFF – стан, 3 і 5 – увімкнути й вимкнути ліміт, 8 – вимкнути швидку зарядку.
fn energy(code: u32) -> Result<u32, i32> {
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
    let fail = |e: std::io::Error| e.raw_os_error().unwrap_or(-1);
    let f = std::fs::OpenOptions::new().access_mode(3).open(r"\\.\EnergyDrv").map_err(fail)?;
    let (mut out, mut n) = (0u32, 0);
    let ok = unsafe {
        windows_sys::Win32::System::IO::DeviceIoControl(f.as_raw_handle() as _, 0x8310_20F8, &code as *const u32 as _, 4,
            &mut out as *mut u32 as _, 4, &mut n, std::ptr::null_mut())
    };
    if ok == 0 { Err(fail(std::io::Error::last_os_error())) } else { Ok(out) }
}

/// Вмикає ліміт обома шляхами й записує відповіді: на різних прошивках діє різний.
fn charge_limit(w: &Wmi, on: bool) -> Res<()> {
    let code = |r: &Result<u32, i32>| match r { Ok(v) => format!("{v:X}"), Err(e) => format!("помилка {e}") };
    let old = energy(0xFF);
    let mut driver = false;
    if let Ok(v) = old {
        if on && v & RAPID != 0 { let _ = energy(8); }
        driver = energy(if on { 3 } else { 5 }).is_ok();
    }
    let before = w.feature(CHARGE_LIMIT);
    let sent = w.call("LENOVO_OTHER_METHOD", "SetFeatureValue", &[("IDs", Arg::U32(CHARGE_LIMIT)), ("value", Arg::U32(on as u32))]);
    std::thread::sleep(Duration::from_millis(300));
    let n = |r: &Res<u32>| r.as_ref().map_or("–".into(), |v| format!("{v:X}"));
    *CHARGE_INFO.lock().unwrap() = format!("W {}/{}/{}, D {}/{}", n(&before),
        match &sent { Ok(Some(v)) => format!("{v:X}"), Ok(None) => "ок".into(), Err(_) => "помилка".into() },
        n(&w.feature(CHARGE_LIMIT)), code(&old), code(&energy(0xFF)));
    if driver { Ok(()) } else { sent.map(|_| ()) }
}

const FAN_RPM: u32 = 0x0403_0001;
const CPU_TEMP: u32 = 0x0504_0000;
/// SPL, SPPT, FPPT.
const WATTS: [u32; 3] = [0x0102_FF00, 0x0101_FF00, 0x0103_FF00];

/// Таблиця прошивки: заголовок і десять швидкостей у відсотках.
fn fan_table(curve: &[u8; 10]) -> Vec<u8> {
    let mut t = vec![0u8; 64];
    t[0] = 1;
    for (i, v) in curve.iter().enumerate() { t[6 + i * 2] = *v; }
    t
}

pub fn on_ac() -> bool {
    let mut p: SYSTEM_POWER_STATUS = unsafe { std::mem::zeroed() };
    unsafe { GetSystemPowerStatus(&mut p) };
    p.ACLineStatus != 0
}

fn config_pad() -> Option<hidapi::HidDevice> {
    let api = hidapi::HidApi::new().ok()?;
    let d = api.device_list().find(|d| d.vendor_id() == raw::VID && raw::PIDS.contains(&d.product_id())
        && d.usage_page() == raw::USAGE_PAGE && d.interface_number() == raw::CONFIG_INTERFACE)?;
    d.open_device(&api).ok()
}

fn volume() -> windows::core::Result<IAudioEndpointVolume> {
    unsafe {
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        all.GetDefaultAudioEndpoint(eRender, eMultimedia)?.Activate(CLSCTX_ALL, None)
    }
}

fn radios() -> windows::core::Result<Vec<Radio>> { Ok(Radio::GetRadiosAsync()?.join()?.into_iter().collect()) }

// ---------- екран ----------

fn size(m: &DEVMODEW) -> (u32, u32) { (m.dmPelsWidth, m.dmPelsHeight) }

fn mode(n: u32) -> Option<DEVMODEW> {
    let mut m: DEVMODEW = unsafe { std::mem::zeroed() };
    m.dmSize = size_of::<DEVMODEW>() as u16;
    (unsafe { EnumDisplaySettingsW(std::ptr::null(), n, &mut m) } != 0).then_some(m)
}

fn displays() -> Vec<DEVMODEW> { (0..).map_while(mode).filter(|m| m.dmBitsPerPel == 32 && m.dmDisplayFrequency > 1).collect() }

fn current_display() -> ((u32, u32), u32) { mode(ENUM_CURRENT_SETTINGS).map_or(((0, 0), 0), |m| (size(&m), m.dmDisplayFrequency)) }

/// До трьох роздільностей з пропорціями екрана й частоти для поточної.
fn display_choices(all: &[((u32, u32), u32)], now: (u32, u32)) -> (Vec<(u32, u32)>, Vec<u32>) {
    let Some(best) = all.iter().map(|m| m.0).max_by_key(|s| s.0 * s.1) else { return (vec![], vec![]) };
    let mut sizes: Vec<_> = all.iter().map(|m| m.0).filter(|s| s.0 * best.1 == s.1 * best.0).collect();
    sizes.sort();
    sizes.dedup();
    let usual = [(1280, 800), (1600, 1000), (1920, 1200)];
    if usual.iter().filter(|u| sizes.contains(u)).count() >= 2 { sizes.retain(|s| usual.contains(s)); }
    let sizes = sizes.split_off(sizes.len().saturating_sub(3));
    let mut rates: Vec<_> = all.iter().filter(|m| m.0 == now).map(|m| m.1).collect();
    rates.sort();
    rates.dedup();
    // 59 і 119 Гц – ті самі 60 і 120.
    let near: Vec<u32> = rates.iter().filter(|r| !rates.contains(&(**r + 1))).copied().collect();
    let skip = near.len().saturating_sub(4);
    (sizes, near[skip..].to_vec())
}

fn set_display(fits: impl Fn(&DEVMODEW) -> bool) -> Res<()> {
    let (_, rate) = current_display();
    let m = displays().into_iter().filter(|m| fits(m))
        .min_by_key(|m| m.dmDisplayFrequency.abs_diff(rate)).ok_or("Екран не підтримує цей режим")?;
    let r = unsafe { ChangeDisplaySettingsExW(std::ptr::null(), &m, std::ptr::null_mut(), CDS_UPDATEREGISTRY, std::ptr::null()) };
    if r == DISP_CHANGE_SUCCESSFUL { Ok(()) } else { Err("Не вдалося змінити режим екрана".into()) }
}

// ---------- навантаження ----------

/// (простій, усього) з моменту запуску Windows.
fn cpu_times() -> Option<(u64, u64)> {
    let mut t: [FILETIME; 3] = unsafe { std::mem::zeroed() };
    let [idle, kernel, user] = &mut t;
    if unsafe { GetSystemTimes(idle, kernel, user) } == 0 { return None; }
    let n = |f: &FILETIME| (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64;
    Some((n(idle), n(kernel) + n(user))) // час ядра вже містить простій
}

struct Gpu { query: isize, engines: isize, memory: isize, total: u64 }

impl Gpu {
    fn open() -> Option<Gpu> {
        unsafe {
            let (mut query, mut engines, mut memory) = (0, 0, 0);
            if PdhOpenQueryW(std::ptr::null(), 0, &mut query as *mut _ as _) != 0 { return None; }
            let mut g = Gpu { query, engines: 0, memory: 0, total: 0 };
            if PdhAddEnglishCounterW(query as _, wide(r"\GPU Engine(*engtype_3D)\Utilization Percentage").as_ptr(), 0, &mut engines as *mut _ as _) != 0 { return None; }
            g.engines = engines;
            if PdhAddEnglishCounterW(query as _, wide(r"\GPU Adapter Memory(*)\Dedicated Usage").as_ptr(), 0, &mut memory as *mut _ as _) == 0 { g.memory = memory; }
            g.total = (|| {
                let f: IDXGIFactory1 = CreateDXGIFactory1()?;
                windows::core::Result::Ok(f.EnumAdapters1(0)?.GetDesc1()?.DedicatedVideoMemory as u64)
            })().unwrap_or(0);
            PdhCollectQueryData(query as _);
            Some(g)
        }
    }

    fn sum(counter: isize) -> Option<f64> {
        unsafe {
            let (mut bytes, mut n) = (0, 0);
            PdhGetFormattedCounterArrayW(counter as _, PDH_FMT_DOUBLE, &mut bytes, &mut n, std::ptr::null_mut());
            if bytes == 0 { return None; }
            let mut buf = vec![0u64; bytes as usize / 8 + 1];
            let items = buf.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
            if PdhGetFormattedCounterArrayW(counter as _, PDH_FMT_DOUBLE, &mut bytes, &mut n, items) != 0 { return None; }
            Some(std::slice::from_raw_parts(items, n as usize).iter().filter(|i| i.FmtValue.CStatus <= 1)
                .map(|i| i.FmtValue.Anonymous.doubleValue).sum())
        }
    }

    fn read(&self) -> Option<(f32, Option<f32>)> {
        if unsafe { PdhCollectQueryData(self.query as _) } != 0 { return None; }
        let gpu = (Self::sum(self.engines)? / 100.0).clamp(0.0, 1.0) as f32;
        let used = if self.memory != 0 && self.total > 0 { Self::sum(self.memory) } else { None };
        Some((gpu, used.map(|u| (u / self.total as f64).clamp(0.0, 1.0) as f32)))
    }
}

impl Drop for Gpu { fn drop(&mut self) { unsafe { PdhCloseQuery(self.query as _) }; } }

// ---------- WMI ----------

enum Arg { U32(u32), U8(u8), Bytes(Vec<u8>) }

impl Arg {
    fn variant(&self) -> VARIANT {
        match self {
            Arg::U32(v) => VARIANT::from(*v as i32), // WMI передає uint32 як VT_I4
            Arg::U8(v) => VARIANT::from(*v),
            Arg::Bytes(b) => unsafe {
                let array = windows::Win32::System::Ole::SafeArrayCreateVector(VT_UI1, 0, b.len() as u32);
                for (i, v) in b.iter().enumerate() {
                    let _ = windows::Win32::System::Ole::SafeArrayPutElement(array, &(i as i32), v as *const u8 as _);
                }
                let mut inner = VARIANT_0_0 { vt: windows::Win32::System::Variant::VARENUM(VT_ARRAY.0 | VT_UI1.0), ..Default::default() };
                inner.Anonymous.parray = array;
                let mut v = VARIANT::default();
                v.Anonymous.Anonymous = std::mem::ManuallyDrop::new(inner);
                v
            },
        }
    }
}

struct Wmi(IWbemServices);

impl Wmi {
    fn connect() -> Res<Wmi> { Self::connect_to("root\\WMI") }

    fn connect_to(space: &str) -> Res<Wmi> {
        unsafe {
            let l: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER).map_err(text)?;
            let none = BSTR::new();
            let s = l.ConnectServer(&BSTR::from(space), &none, &none, &none, 0, &none, None).map_err(text)?;
            // 10 – перевірка Windows, 0 – без окремої авторизації.
            CoSetProxyBlanket(&s, 10, 0, PCWSTR::null(), RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE, None, EOAC_NONE).map_err(text)?;
            Ok(Wmi(s))
        }
    }

    fn first(&self, class: &str) -> Res<IWbemClassObject> {
        unsafe {
            let list = self.0.CreateInstanceEnum(&BSTR::from(class), WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY, None).map_err(text)?;
            let _ = CoSetProxyBlanket(&list, 10, 0, PCWSTR::null(), RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE, None, EOAC_NONE);
            let (mut one, mut n) = ([None], 0);
            list.Next(3000, &mut one, &mut n).ok().map_err(text)?;
            one[0].take().ok_or_else(|| format!("Приставка не має {class}"))
        }
    }

    fn get(o: &IWbemClassObject, name: PCWSTR) -> Option<VARIANT> {
        let mut v = VARIANT::default();
        unsafe { o.Get(name, 0, &mut v, None, None) }.ok()?;
        Some(v)
    }

    fn number(o: &IWbemClassObject, name: PCWSTR) -> Option<u32> {
        let v = Self::get(o, name)?;
        unsafe {
            let v = &v.Anonymous.Anonymous;
            match v.vt {
                VT_I4 | VT_UI4 => Some(v.Anonymous.ulVal),
                VT_I2 | VT_UI2 => Some(v.Anonymous.uiVal as u32),
                VT_UI1 => Some(v.Anonymous.bVal as u32),
                _ => None,
            }
        }
    }

    fn string(o: &IWbemClassObject, name: PCWSTR) -> Option<BSTR> {
        let v = Self::get(o, name)?;
        unsafe { (v.Anonymous.Anonymous.vt == VT_BSTR).then(|| (*v.Anonymous.Anonymous.Anonymous.bstrVal).clone()) }
    }

    fn property(&self, class: &str, name: &str) -> Option<u32> {
        Self::number(&self.first(class).ok()?, PCWSTR(wide(name).as_ptr()))
    }

    /// Викликає метод і повертає число з відповіді (Data або Value), якщо воно є.
    fn call(&self, class: &str, method: &str, args: &[(&str, Arg)]) -> Res<Option<u32>> {
        let target = self.first(class)?;
        let path = Self::string(&target, w!("__PATH")).ok_or("WMI: немає шляху")?;
        self.exec(&path, class, method, args)
    }

    fn exec(&self, path: &BSTR, class: &str, method: &str, args: &[(&str, Arg)]) -> Res<Option<u32>> {
        let fail = |e| format!("{method}: {}", text(e));
        unsafe {
            let mut def = None;
            self.0.GetObject(&BSTR::from(class), WBEM_GENERIC_FLAG_TYPE(0), None, Some(&mut def), None).map_err(fail)?;
            let (mut input, mut unused) = (None, None);
            def.ok_or("WMI: немає класу")?.GetMethod(PCWSTR(wide(method).as_ptr()), 0, &mut input, &mut unused).map_err(fail)?;
            let input = match input { Some(i) => Some(i.SpawnInstance(0).map_err(fail)?), None => None };
            for (name, a) in args {
                let i = input.as_ref().ok_or_else(|| format!("{method}: без параметрів"))?;
                i.Put(PCWSTR(wide(name).as_ptr()), 0, &a.variant(), 0).map_err(fail)?;
            }
            let mut out = None;
            self.0.ExecMethod(path, &BSTR::from(method), WBEM_GENERIC_FLAG_TYPE(0), None, input.as_ref(), Some(&mut out), None).map_err(fail)?;
            Ok(out.and_then(|o: IWbemClassObject| [w!("Data"), w!("Value"), w!("ReturnValue")].iter().find_map(|n| Self::number(&o, *n))))
        }
    }

    fn feature(&self, id: u32) -> Res<u32> {
        self.call("LENOVO_OTHER_METHOD", "GetFeatureValue", &[("IDs", Arg::U32(id))])?.ok_or_else(|| "WMI: порожня відповідь".into())
    }

    fn set_feature(&self, id: u32, v: u32) -> Res<()> {
        self.call("LENOVO_OTHER_METHOD", "SetFeatureValue", &[("IDs", Arg::U32(id)), ("value", Arg::U32(v))]).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fan_table_matches_firmware_layout() {
        let t = fan_table(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 10]);
        assert_eq!((t.len(), t[0], t[1]), (64, 1, 0));
        assert_eq!(&t[6..26], [1, 0, 2, 0, 3, 0, 4, 0, 5, 0, 6, 0, 7, 0, 8, 0, 9, 0, 10, 0]);
    }

    #[test]
    fn display_choices_match_the_screen() {
        let mut all = vec![];
        for s in [(800, 600), (1280, 800), (1440, 900), (1600, 1000), (1680, 1050), (1920, 1080), (1920, 1200)] {
            for r in [59, 60, 119, 120] { all.push((s, r)); }
        }
        assert_eq!(display_choices(&all, (1920, 1200)), (vec![(1280, 800), (1600, 1000), (1920, 1200)], vec![60, 120]));
        assert_eq!(display_choices(&[], (1, 1)), (vec![], vec![]));
    }

    /// Справжній виклик WMI: числовий і текстовий шлях той самий, що й для класів Lenovo.
    #[test]
    fn wmi_method_call_works() {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let w = Wmi::connect_to("root\\default").unwrap();
        // EnumKey без підключа: перелік кореня HKLM, 0 – успіх.
        let r = w.exec(&BSTR::from("StdRegProv"), "StdRegProv", "EnumKey", &[("hDefKey", Arg::U32(0x8000_0002))]);
        assert_eq!(r, Ok(Some(0)));
        let os = Wmi::connect_to("root\\cimv2").unwrap();
        let one = os.first("Win32_OperatingSystem").unwrap();
        assert!(Wmi::string(&one, w!("__PATH")).is_some_and(|p| p.to_string().contains("Win32_OperatingSystem")));
        assert!(w.exec(&BSTR::from("StdRegProv"), "StdRegProv", "NoSuchMethod", &[]).is_err());
        assert!(w.first("NoSuchClass").is_err());
        let v = Arg::Bytes(vec![7; 64]).variant();
        assert_eq!(unsafe { v.Anonymous.Anonymous.vt.0 }, VT_ARRAY.0 | VT_UI1.0);
    }
}
