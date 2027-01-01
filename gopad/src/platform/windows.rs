mod draw;
mod frames;
mod hardware;
mod keyboard;
mod links;
mod mixer;
mod monitor;
mod panel;
mod radeon;
mod typing;

use super::{Diag, Drivers, Foreground};
use crate::engine::{Input, Output};
use crate::keys::Key;
use crate::model::{Btn, Config, Mouse};
use crate::raw;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use vigem_client::{Client, TargetId, XButtons, XGamepad, Xbox360Wired};
use windows_sys::Win32::Devices::DeviceAndDriverInstallation as cm;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Media::timeBeginPeriod;
use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
use windows_sys::Win32::System::LibraryLoader::*;
use windows_sys::Win32::System::Services::*;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const RESCAN: Duration = Duration::from_secs(1);

fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }

fn from_wide(b: &[u16]) -> String {
    String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())])
}

// ---------- XInput ----------

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct XState { packet: u32, buttons: u16, lt: u8, rt: u8, lx: i16, ly: i16, rx: i16, ry: i16 }

/// XINPUT_CAPABILITIES_EX: недокументована, але стабільна з Windows 8.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct XCapsEx { caps: [u8; 20], vid: u16, pid: u16, version: u16, unk1: u16, unk2: u32 }

struct XInput {
    get: unsafe extern "system" fn(u32, *mut XState) -> u32,
    set: unsafe extern "system" fn(u32, *const [u16; 2]) -> u32,
    caps_ex: Option<unsafe extern "system" fn(u32, u32, u32, *mut XCapsEx) -> u32>,
}

impl XInput {
    fn load() -> Option<XInput> {
        unsafe {
            let lib = LoadLibraryExW(wide("xinput1_4.dll").as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
            if lib.is_null() { return None; }
            let get = GetProcAddress(lib, c"XInputGetState".as_ptr() as _)?;
            let set = GetProcAddress(lib, c"XInputSetState".as_ptr() as _)?;
            let caps = GetProcAddress(lib, 108 as *const u8);
            Some(XInput { get: std::mem::transmute(get), set: std::mem::transmute(set), caps_ex: caps.map(|f| std::mem::transmute(f)) })
        }
    }

    fn state(&self, i: u32) -> Option<XState> {
        let mut s = XState::default();
        (unsafe { (self.get)(i, &mut s) } == 0).then_some(s)
    }

    fn ids(&self, i: u32) -> (u16, u16) {
        let mut c = XCapsEx::default();
        match self.caps_ex {
            Some(f) if unsafe { f(1, i, 0, &mut c) } == 0 => (c.vid, c.pid),
            _ => (0, 0),
        }
    }

    /// Вбудований геймпад, а якщо його не впізнано – перший справжній.
    fn find(&self, skip: Option<u32>) -> Option<(u32, u16, u16)> {
        let found: Vec<_> = (0..4)
            .filter(|i| Some(*i) != skip && self.state(*i).is_some())
            .map(|i| { let (v, p) = self.ids(i); (i, v, p) })
            .collect();
        found.iter().find(|f| f.1 == raw::VID).or(found.first()).copied()
    }
}

const XMAP: [(u16, Btn); 14] = [
    (0x0001, Btn::Up), (0x0002, Btn::Down), (0x0004, Btn::Left), (0x0008, Btn::Right),
    (0x0010, Btn::Menu), (0x0020, Btn::View), (0x0040, Btn::L3), (0x0080, Btn::R3),
    (0x0100, Btn::LB), (0x0200, Btn::RB), (0x1000, Btn::A), (0x2000, Btn::B),
    (0x4000, Btn::X), (0x8000, Btn::Y),
];

fn axis(v: i16) -> f32 { (v as f32 / 32767.0).max(-1.0) }
fn unaxis(v: f32) -> i16 { (v.clamp(-1.0, 1.0) * 32767.0) as i16 }

fn from_x(s: &XState) -> Input {
    Input {
        buttons: XMAP.iter().filter(|(b, _)| s.buttons & b != 0).fold(0, |m, (_, b)| m | b.bit()),
        lx: axis(s.lx), ly: axis(s.ly), rx: axis(s.rx), ry: axis(s.ry),
        lt: s.lt as f32 / 255.0, rt: s.rt as f32 / 255.0,
        gyro: [0.0; 2],
    }
}

fn to_x(i: &Input) -> XGamepad {
    let mut b = XMAP.iter().filter(|(_, b)| i.buttons & b.bit() != 0).fold(0, |m, (x, _)| m | x);
    if i.buttons & Btn::Guide.bit() != 0 { b |= 0x0400; }
    XGamepad {
        buttons: XButtons { raw: b },
        left_trigger: (i.lt * 255.0) as u8, right_trigger: (i.rt * 255.0) as u8,
        thumb_lx: unaxis(i.lx), thumb_ly: unaxis(i.ly), thumb_rx: unaxis(i.rx), thumb_ry: unaxis(i.ry),
    }
}

// ---------- службовий канал: Legion L/R, Y1, Y2 ----------

#[derive(Default)]
struct RawState { open: bool, report: Vec<u8>, devices: Vec<String> }

fn raw_reader(state: Arc<Mutex<RawState>>) {
    let set = |f: &dyn Fn(&mut RawState)| f(&mut state.lock().unwrap());
    let Ok(mut api) = hidapi::HidApi::new() else { return };
    loop {
        let _ = api.refresh_devices();
        let ours: Vec<_> = api.device_list()
            .filter(|d| d.vendor_id() == raw::VID && raw::PIDS.contains(&d.product_id())).collect();
        let list: Vec<String> = ours.iter().map(|d| format!("{:04X}:{:04X} інтерфейс {} сторінка {:04X}:{:04X}",
            d.vendor_id(), d.product_id(), d.interface_number(), d.usage_page(), d.usage())).collect();
        set(&|s| s.devices = list.clone());
        let dev = ours.iter()
            .find(|d| d.usage_page() == raw::USAGE_PAGE && d.interface_number() == raw::INTERFACE)
            .and_then(|d| d.open_device(&api).ok());
        if let Some(dev) = dev {
            set(&|s| s.open = true);
            let mut buf = [0u8; 64];
            // Лише читаємо: у контролер програма нічого не записує.
            while let Ok(n) = dev.read_timeout(&mut buf, 1000) {
                if n > 0 { set(&|s| s.report = buf[..n].to_vec()); }
            }
            set(&|s| { s.open = false; s.report.clear(); });
        }
        std::thread::sleep(RESCAN);
    }
}

// ---------- клавіатура й миша ----------

fn key_input(k: &Key, down: bool) -> INPUT {
    let mut flags = if down { 0 } else { KEYEVENTF_KEYUP };
    if k.ext { flags |= KEYEVENTF_EXTENDEDKEY; }
    if k.scan != 0 { flags |= KEYEVENTF_SCANCODE; }
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT {
        wVk: k.vk, wScan: k.scan, dwFlags: flags, time: 0, dwExtraInfo: 0 } } }
}

fn mouse_input(dx: i32, dy: i32, data: i32, flags: u32) -> INPUT {
    INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT {
        dx, dy, mouseData: data as u32, dwFlags: flags, time: 0, dwExtraInfo: 0 } } }
}

fn mouse_button(m: Mouse, down: bool) -> INPUT {
    let (on, off, data) = match m {
        Mouse::Left => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, 0),
        Mouse::Right => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, 0),
        Mouse::Middle => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, 0),
        Mouse::Back => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, 1),
        _ => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, 2),
    };
    mouse_input(0, 0, data, if down { on } else { off })
}

/// Вібрація: гра просить її у віртуального геймпада, а ми передаємо справжньому.
struct Rumble { slot: AtomicU32, level: AtomicU32 }
const NO_SLOT: u32 = u32::MAX;
static RUMBLE: Rumble = Rumble { slot: AtomicU32::new(NO_SLOT), level: AtomicU32::new(3) };

/// 3 – як просить гра, 2 і 1 – слабше, 0 – немає.
fn soften(motor: u8, level: u32) -> u16 { (motor as u32 * 257 * [0, 35, 65, 100][level.min(3) as usize] / 100) as u16 }

impl Rumble {
    fn play(&self, set: unsafe extern "system" fn(u32, *const [u16; 2]) -> u32, large: u8, small: u8) {
        let (slot, level) = (self.slot.load(Ordering::SeqCst), self.level.load(Ordering::SeqCst));
        if slot != NO_SLOT { unsafe { set(slot, &[soften(large, level), soften(small, level)]) }; }
    }
}

/// Ціла частина накопиченого значення; дробова лишається на наступний раз.
fn take(acc: &mut f32) -> i32 { let v = acc.trunc(); *acc -= v; v as i32 }

// ---------- головне ----------

pub struct Backend {
    decoder: raw::Decoder,
    pad_ok: bool,
    hidden: bool,
    x: Option<XInput>,
    slot: Option<(u32, u16, u16)>,
    scanned: Option<Instant>,
    raw: Arc<Mutex<RawState>>,
    keys: Vec<&'static Key>,
    mouse: Vec<Mouse>,
    acc: [f32; 4],
    pad: Option<Xbox360Wired<Client>>,
    pad_slot: Option<u32>,
}

impl Backend {
    pub fn new() -> Self {
        restore_pad(); // якщо минулого разу програму вимкнули аварійно
        unsafe { timeBeginPeriod(2) };
        let raw = Arc::new(Mutex::new(RawState::default()));
        let r = raw.clone();
        std::thread::spawn(move || raw_reader(r));
        Backend { x: XInput::load(), slot: None, scanned: None, raw, keys: vec![], mouse: vec![],
            acc: [0.0; 4], decoder: Default::default(), pad_ok: true, hidden: false, pad: None, pad_slot: None }
    }

    pub fn vibration(&mut self, level: u8) { RUMBLE.level.store(level as u32, Ordering::SeqCst); }

    pub fn poll(&mut self) -> (Input, bool) {
        let gyro = raw::gyro(&self.raw.lock().unwrap().report).unwrap_or_default();
        let (mut i, on) = self.poll_buttons();
        i.gyro = gyro;
        RUMBLE.slot.store(self.slot.map_or(NO_SLOT, |s| s.0), Ordering::SeqCst);
        (i, on)
    }

    fn poll_buttons(&mut self) -> (Input, bool) {
        let raw = self.decoder.read(&self.raw.lock().unwrap().report);
        let Some(x) = &self.x else { return (raw.unwrap_or_default(), raw.is_some()) };
        if self.pad.is_some() && self.pad_slot.is_none() {
            self.pad_slot = self.pad.as_mut().and_then(|p| p.get_user_index().ok());
        }
        let mut state = self.slot.and_then(|s| x.state(s.0));
        // Опитувати порожні гнізда повільно, тому шукаємо не частіше ніж раз на секунду.
        let unsure = state.is_none() || self.slot.is_none_or(|s| s.1 != raw::VID);
        if unsure && self.scanned.is_none_or(|t| t.elapsed() > RESCAN) {
            self.scanned = Some(Instant::now());
            // Щоб не прочитати власний віртуальний геймпад, беремо лише впізнаний,
            // якщо гніздо віртуального невідоме або є службовий канал.
            let blind = self.pad.is_some() && (self.pad_slot.is_none() || raw.is_some());
            self.slot = x.find(self.pad_slot).filter(|s| !blind || s.1 == raw::VID);
            state = self.slot.and_then(|s| x.state(s.0));
        }
        match state {
            Some(s) => {
                let mut i = from_x(&s);
                if let Some(raw) = raw {
                    self.decoder.learn(&raw, &i);
                    // Сховане XInput може віддавати порожнім, тому із заміною зводимо обидва канали.
                    if self.pad.is_some() { return (raw::merge(raw, i), true); }
                    let extra = [Btn::LegionL, Btn::LegionR, Btn::Y1, Btn::Y2].iter().fold(0, |m, b| m | b.bit());
                    i.buttons |= raw.buttons & extra;
                }
                (i, true)
            }
            None => (raw.unwrap_or_default(), raw.is_some()),
        }
    }

    pub fn apply(&mut self, o: &Output) {
        let mut ev: Vec<INPUT> = vec![];
        for k in self.keys.iter().rev() {
            if !o.keys.iter().any(|n| n.name == k.name) { ev.push(key_input(k, false)); }
        }
        for k in &o.keys {
            if !self.keys.iter().any(|n| n.name == k.name) { ev.push(key_input(k, true)); }
        }
        for m in &self.mouse { if !o.mouse.contains(m) { ev.push(mouse_button(*m, false)); } }
        for m in &o.mouse { if !self.mouse.contains(m) { ev.push(mouse_button(*m, true)); } }
        self.keys = o.keys.clone();
        self.mouse = o.mouse.clone();

        for (a, v) in self.acc.iter_mut().zip([o.dx, o.dy, o.wheel, o.hwheel]) { *a += v; }
        let (dx, dy) = (take(&mut self.acc[0]), take(&mut self.acc[1]));
        if dx != 0 || dy != 0 { ev.push(mouse_input(dx, dy, 0, MOUSEEVENTF_MOVE)); }
        let (w, h) = (take(&mut self.acc[2]), take(&mut self.acc[3]));
        if w != 0 { ev.push(mouse_input(0, 0, w * 120, MOUSEEVENTF_WHEEL)); }
        if h != 0 { ev.push(mouse_input(0, 0, h * 120, MOUSEEVENTF_HWHEEL)); }
        if !ev.is_empty() {
            unsafe { SendInput(ev.len() as u32, ev.as_ptr(), size_of::<INPUT>() as i32) };
        }
        if let Some(p) = &mut self.pad { self.pad_ok = p.update(&to_x(&o.pad)).is_ok(); }
    }

    /// Чи приймає ViGEmBus натискання.
    pub fn pad_alive(&self) -> bool { self.pad_ok }

    pub fn is_hidden(&self) -> bool { self.hidden }

    /// Вмикає повну заміну: `Some(true)` ще й ховає справжній геймпад, `None` вимикає все.
    pub fn set_virtual(&mut self, hide: Option<bool>) -> Result<(), String> {
        let Some(hide) = hide else {
            restore_pad();
            self.hidden = false;
            self.pad_ok = true;
            self.pad = None; // від’єднується сам
            if let Some(x) = &self.x { RUMBLE.play(x.set, 0, 0); }
            self.pad_slot = None;
            self.scanned = None;
            return Ok(());
        };
        let hide = hide && hidhide_cli().is_some();
        if self.pad.is_some() { return Ok(()); }
        let client = Client::connect().map_err(|e| format!("ViGEmBus не відповідає: {e}"))?;
        let mut pad = Xbox360Wired::new(client, TargetId::XBOX360_WIRED);
        // Спершу ховаємо справжній: якщо не вийде, гра не отримає два геймпади.
        if hide { hide_physical()?; }
        if let Err(e) = pad.plugin().and_then(|_| pad.wait_ready()) {
            restore_pad();
            return Err(format!("Не вдалося створити віртуальний геймпад: {e}"));
        }
        self.pad_slot = pad.get_user_index().ok();
        if let (Some(x), Ok(wait)) = (&self.x, pad.request_notification()) {
            let set = x.set;
            wait.spawn_thread(move |_, n| RUMBLE.play(set, n.large_motor, n.small_motor));
        }
        self.pad = Some(pad);
        self.hidden = hide;
        self.slot = None;
        self.scanned = None;
        Ok(())
    }

    pub fn diag(&self) -> Diag {
        let r = self.raw.lock().unwrap();
        Diag { xinput: self.slot, raw_open: r.open, raw_report: r.report.clone(), devices: r.devices.clone() }
    }
}

// ---------- HidHide ----------

fn hidhide_cli() -> Option<PathBuf> {
    let p = PathBuf::from(std::env::var_os("ProgramFiles")?)
        .join(r"Nefarius Software Solutions\HidHide\x64\HidHideCLI.exe");
    p.exists().then_some(p)
}

fn hidhide(args: &[&str]) -> Result<(), String> {
    let cli = hidhide_cli().ok_or("HidHide не встановлено")?;
    let out = Command::new(cli).args(args).creation_flags(CREATE_NO_WINDOW).output()
        .map_err(|e| format!("HidHide не запускається: {e}"))?;
    if out.status.success() { return Ok(()); }
    Err(format!("HidHide: {}", String::from_utf8_lossy(&out.stderr).trim()))
}

fn hidden_list() -> PathBuf { Config::dir().join("hidden.json") }

/// Ідентифікатори ігрової частини контролера. Сенсорну панель, клавіатуру й службовий
/// канал не чіпаємо: вони потрібні системі та нам.
fn gamepad_instances() -> Vec<String> {
    let mut out: Vec<String> = vec![];
    let filter = wide("HID");
    let flags = cm::CM_GETIDLIST_FILTER_ENUMERATOR | cm::CM_GETIDLIST_FILTER_PRESENT;
    unsafe {
        let mut len = 0;
        if cm::CM_Get_Device_ID_List_SizeW(&mut len, filter.as_ptr(), flags) != 0 { return out; }
        let mut buf = vec![0u16; len as usize];
        if cm::CM_Get_Device_ID_ListW(filter.as_ptr(), buf.as_mut_ptr(), len, flags) != 0 { return out; }
        for id in buf.split(|c| *c == 0).filter(|s| !s.is_empty()) {
            let text = String::from_utf16_lossy(id);
            let up = text.to_uppercase();
            if !up.starts_with(r"HID\VID_1A86&PID_E31") || !up.contains("&IG_") { continue; }
            // XInput працює через батьківський USB-вузол, тож ховаємо і його.
            let (mut node, mut parent, mut name) = (0, 0, [0u16; 512]);
            if cm::CM_Locate_DevNodeW(&mut node, wide(&text).as_ptr(), cm::CM_LOCATE_DEVNODE_NORMAL) == 0
                && cm::CM_Get_Parent(&mut parent, node, 0) == 0
                && cm::CM_Get_Device_IDW(parent, name.as_mut_ptr(), name.len() as u32, 0) == 0
            {
                let p = from_wide(&name);
                if p.to_uppercase().contains("VID_1A86") && !out.contains(&p) { out.push(p); }
            }
            out.push(text);
        }
    }
    out
}

fn hide_physical() -> Result<(), String> {
    let ids = gamepad_instances();
    if ids.is_empty() { return Err("Не знайдено вбудований геймпад Legion Go S".into()); }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    hidhide(&["--app-reg", &exe.to_string_lossy()])?;
    // Спершу записуємо список: навіть після збою геймпад можна буде повернути.
    let file = hidden_list();
    std::fs::create_dir_all(file.parent().unwrap()).map_err(|e| e.to_string())?;
    std::fs::write(&file, serde_json::to_string(&ids).unwrap()).map_err(|e| e.to_string())?;
    let hide = || {
        for id in &ids { hidhide(&["--dev-hide", id])?; }
        hidhide(&["--cloak-on"])
    };
    hide().inspect_err(|_| restore_pad())
}

/// Знову показує справжній геймпад усім програмам.
pub fn restore_pad() {
    let Ok(text) = std::fs::read_to_string(hidden_list()) else { return };
    let ids: Vec<String> = serde_json::from_str(&text).unwrap_or_default();
    let ok = ids.iter().all(|id| hidhide(&["--dev-unhide", id]).is_ok());
    if ok || hidhide_cli().is_none() { let _ = std::fs::remove_file(hidden_list()); }
}

pub fn drivers() -> Drivers {
    Drivers { vigem: Client::connect().is_ok(), hidhide: hidhide_cli().is_some() }
}

// ---------- програми ----------

fn exe_of(hwnd: HWND) -> Option<String> {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() { return None; }
        let (mut buf, mut len) = ([0u16; 1024], 1024u32);
        let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len);
        CloseHandle(h);
        if ok == 0 { return None; }
        from_wide(&buf).rsplit('\\').next().map(str::to_lowercase)
    }
}

pub fn foreground_exe() -> Foreground {
    let h = unsafe { GetForegroundWindow() };
    if h.is_null() { return Foreground::Unknown; }
    // Себе впізнаємо за процесом, а не за назвою: файл могли зберегти як «GoPad (1).exe».
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h, &mut pid) };
    if pid == std::process::id() { return Foreground::Own; }
    exe_of(h).map_or(Foreground::Unknown, Foreground::Other)
}

/// Провідник і програми-«плитки» (Параметри, Магазин) у Windows 11 самі гортають хрестовиною.
pub fn shell_reads_dpad() -> bool {
    let mut name = [0u16; 64];
    unsafe { GetClassNameW(GetForegroundWindow(), name.as_mut_ptr(), name.len() as i32) };
    matches!(from_wide(&name).as_str(), "CabinetWClass" | "ApplicationFrameWindow")
}

/// Windows 11 сповільнює програми без видимого вікна; для геймпада це був би ривок.
pub fn stay_fast() {
    unsafe {
        let s = PROCESS_POWER_THROTTLING_STATE {
            Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
            ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED | PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION,
            StateMask: 0,
        };
        SetProcessInformation(GetCurrentProcess(), ProcessPowerThrottling, &s as *const _ as _, size_of_val(&s) as u32);
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
    }
}

pub fn running_apps() -> Vec<String> {
    unsafe extern "system" fn each(h: HWND, list: LPARAM) -> BOOL {
        let list = &mut *(list as *mut Vec<String>);
        if IsWindowVisible(h) != 0 && GetWindowTextLengthW(h) > 0 {
            if let Some(e) = exe_of(h) { if !list.contains(&e) { list.push(e); } }
        }
        1
    }
    let mut list: Vec<String> = vec![];
    unsafe { EnumWindows(Some(each), &mut list as *mut _ as LPARAM) };
    list.retain(|e| !["explorer.exe", "gopad.exe", "textinputhost.exe", "applicationframehost.exe"].contains(&e.as_str()));
    list.sort();
    list
}

fn shell(verb: &str, path: &str, args: &str) -> Result<(), String> {
    let r = unsafe {
        ShellExecuteW(std::ptr::null_mut(), wide(verb).as_ptr(), wide(path).as_ptr(), wide(args).as_ptr(),
            std::ptr::null(), SW_SHOWNORMAL)
    } as isize;
    if r > 32 { Ok(()) } else { Err(format!("Не вдалося запустити {path}")) }
}

pub fn run(path: &str, args: &str) -> Result<(), String> {
    // Гучність програм є в Пульті, параметри Windows для неї не потрібні.
    if path == crate::panel::MIXER {
        unsafe { PostMessageW(tray_window(), WM_PANEL, 1, 0) };
        return Ok(());
    }
    shell("open", path, args)
}

pub fn pick_file() -> Option<String> {
    rfd::FileDialog::new().add_filter("Програми", &["exe", "bat", "cmd", "lnk", "url"])
        .add_filter("Усі файли", &["*"]).pick_file().map(|p| p.to_string_lossy().into_owned())
}

pub fn toggle_keyboard() { unsafe { PostMessageW(tray_window(), WM_KEYBOARD, 0, 0) }; }
pub use hardware::enable_gyro;
pub fn start_hardware(power: crate::panel::Power, charge_limit: Option<bool>) {
    hardware::start(power, charge_limit);
    // Якщо вікна вже створено, вони ще не бачили налаштувань; якщо ні – прочитають самі.
    unsafe { PostMessageW(tray_window(), WM_MONITOR, 0, 0) };
}
pub fn toggle_panel() { unsafe { PostMessageW(tray_window(), WM_PANEL, 0, 0) }; }
pub use typing::{last_touch, quiet_windows_keyboard};
/// Стежить за дотиками до полів введення. Саме стеження дешеве, тож працює завжди.
pub fn start_typing(auto: bool) {
    quiet_windows_keyboard(auto);
    typing::start();
}
pub fn show_keyboard() { unsafe { PostMessageW(tray_window(), WM_KEYBOARD, 1, 0) }; }

pub fn is_admin() -> bool { unsafe { IsUserAnAdmin() != 0 } }

pub fn restart_as_admin() {
    let Ok(exe) = std::env::current_exe() else { return };
    // Новий екземпляр чекає, доки цей закриється.
    if shell("runas", &exe.to_string_lossy(), "--wait").is_ok() { quit(false); }
}

const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";

fn reg(args: &[&str]) -> bool {
    Command::new("reg.exe").args(args).creation_flags(CREATE_NO_WINDOW).output().is_ok_and(|o| o.status.success())
}

fn schtasks(args: &[&str]) -> bool {
    Command::new("schtasks.exe").args(args).creation_flags(CREATE_NO_WINDOW).output().is_ok_and(|o| o.status.success())
}

/// Автозапуск із правами адміністратора: завдання Windows, що не питає дозволу щоразу.
fn has_task() -> bool { schtasks(&["/Query", "/TN", "GoPad"]) }

fn task_xml(exe: &str, user: &str) -> String {
    let esc = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let (exe, user) = (esc(exe), esc(user));
    format!(r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
<Triggers><LogonTrigger><Enabled>true</Enabled><UserId>{user}</UserId></LogonTrigger></Triggers>
<Principals><Principal id="Author"><UserId>{user}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>HighestAvailable</RunLevel></Principal></Principals>
<Settings><MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy><DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries><StopIfGoingOnBatteries>false</StopIfGoingOnBatteries><ExecutionTimeLimit>PT0S</ExecutionTimeLimit><Priority>5</Priority></Settings>
<Actions Context="Author"><Exec><Command>"{exe}"</Command><Arguments>--hidden</Arguments></Exec></Actions>
</Task>"#)
}

fn create_task(exe: &str) -> bool {
    let user = format!("{}\\{}", std::env::var("USERDOMAIN").unwrap_or_default(), std::env::var("USERNAME").unwrap_or_default());
    // Тека програми, а не спільна тимчасова: файл описує запуск із повними правами.
    let file = Config::dir().join("autostart.xml");
    let _ = std::fs::create_dir_all(Config::dir());
    let bytes: Vec<u8> = [0xFEFFu16].into_iter().chain(task_xml(exe, &user).encode_utf16()).flat_map(u16::to_le_bytes).collect();
    let ok = std::fs::write(&file, bytes).is_ok() && schtasks(&["/Create", "/TN", "GoPad", "/XML", &file.to_string_lossy(), "/F"]);
    let _ = std::fs::remove_file(file);
    ok
}

pub fn autostart() -> bool { reg(&["query", RUN_KEY, "/v", "GoPad"]) || has_task() }

/// Файл кожної версії має свою назву, тож автозапуск переводимо на ту, яку відкрили останньою.
pub fn refresh_autostart() { std::thread::spawn(|| if autostart() { let _ = set_autostart(true); }); }

pub fn set_autostart(on: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let cmd = format!("\"{}\" --hidden", exe.display());
    if is_admin() {
        // Обидва способи разом запускали б програму двічі.
        if has_task() && !on && !schtasks(&["/Delete", "/TN", "GoPad", "/F"]) { return Err("Не вдалося змінити автозапуск".into()); }
        if on && create_task(&exe.to_string_lossy()) { reg(&["delete", RUN_KEY, "/v", "GoPad", "/f"]); return Ok(()); }
        if !on { reg(&["delete", RUN_KEY, "/v", "GoPad", "/f"]); return Ok(()); }
    } else if has_task() {
        return Err("Автозапуск має права адміністратора. Щоб змінити його, перезапустіть GoPad як адміністратор".into());
    }
    let ok = if on { reg(&["add", RUN_KEY, "/v", "GoPad", "/t", "REG_SZ", "/d", &cmd, "/f"]) }
        else { reg(&["delete", RUN_KEY, "/v", "GoPad", "/f"]) };
    if ok { Ok(()) } else { Err("Не вдалося змінити автозапуск".into()) }
}

// ---------- Legion Space ----------

/// Програми Lenovo, що реагують на кнопки Legion (за даними Handheld Companion).
const LEGION_APPS: [&str; 3] = ["legionspace.exe", "lsdaemon.exe", "legiongoquicksettings.exe"];
const LEGION_SERVICE: &str = "DAService";

fn processes(wanted: &[&str]) -> Vec<u32> {
    let mut out = vec![];
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE { return out; }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(snap, &mut e);
        while more != 0 {
            if wanted.contains(&from_wide(&e.szExeFile).to_lowercase().as_str()) { out.push(e.th32ProcessID); }
            more = Process32NextW(snap, &mut e);
        }
        CloseHandle(snap);
    }
    out
}

pub fn is_running(exe: &str) -> bool { !processes(&[exe]).is_empty() }

pub fn legion_space_running() -> bool { !processes(&LEGION_APPS).is_empty() }

pub fn close_legion_space() {
    for pid in processes(&LEGION_APPS) {
        unsafe {
            let h = OpenProcess(PROCESS_TERMINATE, 0, pid);
            if h.is_null() { continue; }
            TerminateProcess(h, 0);
            CloseHandle(h);
        }
    }
}

/// Тип запуску служби Lenovo: 2 – автоматично, 3 – вручну, 4 – вимкнено.
pub fn legion_service_start() -> Option<u32> {
    let key = format!(r"HKLM\SYSTEM\CurrentControlSet\Services\{LEGION_SERVICE}");
    let out = Command::new("reg.exe").args(["query", &key, "/v", "Start"]).creation_flags(CREATE_NO_WINDOW).output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    u32::from_str_radix(text.split("0x").nth(1)?.split_whitespace().next()?, 16).ok()
}

/// Вмикає або вимикає Legion Space. Службу змінює окремий процес із правами адміністратора.
pub fn set_legion_space(on: bool, start: Option<u32>) -> Result<(), String> {
    let mode = if !on { 4 } else if start == Some(3) { 3 } else { 2 };
    if is_admin() {
        std::thread::spawn(move || change_legion(mode));
        return Ok(());
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    shell("runas", &exe.to_string_lossy(), &format!("{LEGION_ARG} {mode}"))
        .map_err(|_| "Без дозволу адміністратора Legion Space не змінити".into())
}

const LEGION_ARG: &str = "--legion-service";

/// true, якщо процес запущено лише для зміни служби й він уже все зробив.
pub fn elevated_task() -> bool {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) != Some(LEGION_ARG) { return false; }
    if let Some(mode @ 2..=4) = args.get(2).and_then(|m| m.parse().ok()) { change_legion(mode); }
    true
}

fn change_legion(mode: u32) {
    unsafe {
        let m = OpenSCManagerW(std::ptr::null(), std::ptr::null(), SC_MANAGER_CONNECT);
        let svc = OpenServiceW(m, wide(LEGION_SERVICE).as_ptr(), SERVICE_CHANGE_CONFIG | SERVICE_START | SERVICE_STOP);
        if !svc.is_null() {
            let null = std::ptr::null();
            ChangeServiceConfigW(svc, SERVICE_NO_CHANGE, mode, SERVICE_NO_CHANGE, null, null,
                std::ptr::null_mut(), null, null, null, null);
            if mode == 4 {
                let mut st: SERVICE_STATUS = std::mem::zeroed();
                ControlService(svc, SERVICE_CONTROL_STOP, &mut st);
            } else {
                StartServiceW(svc, 0, null as _);
            }
            CloseServiceHandle(svc);
        }
        CloseServiceHandle(m);
    }
    if mode != 4 { return; }
    // Служба зупиняється не миттєво й може встигнути знову запустити свої програми.
    for _ in 0..4 {
        close_legion_space();
        std::thread::sleep(Duration::from_millis(700));
    }
}

// ---------- вікно й трей ----------

const TRAY_CLASS: &str = "GoPadTray";
const WM_TRAY: u32 = WM_APP + 1;
const WM_SHOW: u32 = WM_APP + 2;
const WM_TOAST: u32 = WM_APP + 3;
const WM_KEYBOARD: u32 = WM_APP + 4;
const WM_PANEL: u32 = WM_APP + 5;
const WM_MONITOR: u32 = WM_APP + 6;
static QUITTING: AtomicBool = AtomicBool::new(false);

fn main_window() -> HWND { unsafe { FindWindowW(std::ptr::null(), wide(crate::TITLE).as_ptr()) } }

pub fn show_window() {
    unsafe {
        let h = main_window();
        if h.is_null() { return; }
        ShowWindow(h, if IsIconic(h) != 0 { SW_RESTORE } else { SW_SHOW });
        // Windows дозволяє перехопити фокус лише після введення; порожній Alt його імітує.
        let alt = crate::keys::find("Alt").unwrap();
        let ev = [key_input(alt, true), key_input(alt, false)];
        SendInput(2, ev.as_ptr(), size_of::<INPUT>() as i32);
        SetForegroundWindow(h);
    }
}

/// Ховає вікно, якщо воно перед очима. Якщо закрите, згорнуте чи за іншим вікном – показує.
pub fn toggle_window() {
    unsafe {
        let h = main_window();
        if !h.is_null() && IsWindowVisible(h) != 0 && IsIconic(h) == 0 && GetForegroundWindow() == h {
            PostMessageW(h, WM_CLOSE, 0, 0); // як хрестик: вікно ховається, програма працює далі
        } else {
            show_window();
        }
    }
}

pub fn hide_window() { unsafe { ShowWindow(main_window(), SW_HIDE) }; }

fn tray_window() -> HWND { unsafe { FindWindowW(wide(TRAY_CLASS).as_ptr(), std::ptr::null()) } }

/// Другий запуск лише показує вже відкриту програму, а нова версія замінює стару.
pub fn already_running() -> bool {
    unsafe {
        let old = tray_window();
        let mut title = [0u16; 64];
        GetWindowTextW(old, title.as_mut_ptr(), title.len() as i32);
        if !old.is_null() && from_wide(&title) != env!("CARGO_PKG_VERSION") {
            PostMessageW(old, WM_ENDSESSION, 1, 0); // стара версія коректно завершується
            for _ in 0..50 {
                if tray_window().is_null() { return false; }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
        for _ in 0..if std::env::args().any(|a| a == "--wait") { 30 } else { 1 } {
            let h = FindWindowW(wide(TRAY_CLASS).as_ptr(), std::ptr::null());
            if h.is_null() { return false; }
            if std::env::args().any(|a| a == "--wait") { std::thread::sleep(Duration::from_millis(100)); continue; }
            AllowSetForegroundWindow(ASFW_ANY);
            PostMessageW(h, WM_SHOW, 0, 0);
            return true;
        }
        true
    }
}

fn quit(by_hand: bool) {
    if QUITTING.swap(true, Ordering::SeqCst) { return; }
    crate::runtime::shutdown();
    frames::stop();
    // Клавіатура Windows читає налаштування, коли запускається, тож після вимкнення приставки воно має лишитися.
    if by_hand { quiet_windows_keyboard(false); }
    restore_pad();
    unsafe {
        let h = FindWindowW(wide(TRAY_CLASS).as_ptr(), std::ptr::null());
        Shell_NotifyIconW(NIM_DELETE, &tray_data(h));
    }
    std::process::exit(0);
}

fn tray_data(hwnd: HWND) -> NOTIFYICONDATAW {
    let mut d: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    d.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    d.hWnd = hwnd;
    d.uID = 1;
    d
}

unsafe fn add_tray(hwnd: HWND) {
    let mut d = tray_data(hwnd);
    d.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    d.uCallbackMessage = WM_TRAY;
    d.hIcon = LoadIconW(GetModuleHandleW(std::ptr::null()), 1 as _);
    let tip = wide(concat!("GoPad ", env!("CARGO_PKG_VERSION")));
    d.szTip[..tip.len()].copy_from_slice(&tip);
    Shell_NotifyIconW(NIM_ADD, &d);
}

unsafe extern "system" fn tray_proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    static RECREATED: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    let recreated = *RECREATED.get_or_init(|| RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()));
    match msg {
        WM_SHOW => show_window(),
        WM_TOAST => show_toast(),
        WM_KEYBOARD if w == 2 => keyboard::auto_show((l >> 16) as i16 as i32, l as i16 as i32),
        WM_KEYBOARD if w == 3 => keyboard::auto_hide(),
        WM_KEYBOARD => keyboard::toggle(w == 1),
        WM_PANEL if w == 1 => panel::open(crate::panel::Page::Mixer),
        WM_PANEL => panel::toggle(),
        WM_MONITOR => monitor::apply(),
        // Після сну й зміни живлення прошивка скидає вибрані вати.
        WM_POWERBROADCAST if w as u32 == PBT_APMRESUMEAUTOMATIC || w as u32 == PBT_APMPOWERSTATUSCHANGE => {
            static LAST: Mutex<Option<bool>> = Mutex::new(None);
            let ac = hardware::on_ac();
            let changed = LAST.lock().unwrap().replace(ac).is_some_and(|l| l != ac);
            if changed || w as u32 == PBT_APMRESUMEAUTOMATIC {
                std::thread::spawn(|| {
                    std::thread::sleep(Duration::from_secs(3));
                    if let Some(s) = crate::runtime::shared() { hardware::reapply(s.config.lock().unwrap().power.clone()); }
                    if crate::runtime::shared().is_some_and(|s| { let c = s.config.lock().unwrap(); c.presets[c.active].gyro.mode != crate::model::GyroMode::Off }) { enable_gyro(); }
                });
            }
            return 1;
        }
        WM_TRAY if l as u32 == WM_LBUTTONUP => show_window(),
        WM_TRAY if l as u32 == WM_RBUTTONUP => {
            let menu = CreatePopupMenu();
            AppendMenuW(menu, MF_STRING, 1, wide("Відкрити").as_ptr());
            AppendMenuW(menu, MF_STRING, 4, wide("Пульт").as_ptr());
            AppendMenuW(menu, MF_STRING, 3, wide("Клавіатура").as_ptr());
            AppendMenuW(menu, MF_STRING, 2, wide("Вийти").as_ptr());
            let mut p = POINT { x: 0, y: 0 };
            GetCursorPos(&mut p);
            SetForegroundWindow(h);
            let cmd = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY, p.x, p.y, 0, h, std::ptr::null());
            DestroyMenu(menu);
            match cmd { 1 => show_window(), 2 => quit(true), 3 => keyboard::toggle(false), 4 => panel::toggle(), _ => {} }
        }
        // Вихід із системи: повертаємо геймпад, доки є час.
        WM_ENDSESSION if w != 0 => quit(false),
        m if m == recreated => add_tray(h),
        _ => return DefWindowProcW(h, msg, w, l),
    }
    0
}

// ---------- сповіщення поверх гри ----------

const TOAST_CLASS: &str = "GoPadToast";
const TOAST_MS: u32 = 2000;
static TOAST: Mutex<(&str, String)> = Mutex::new(("", String::new()));

/// Показує назву пресета вгорі екрана. Не забирає фокус у гри й пропускає дотики.
pub fn notify(preset: &str) { toast("Пресет", preset); }

fn toast(title: &'static str, text: &str) {
    *TOAST.lock().unwrap() = (title, text.into());
    unsafe { PostMessageW(tray_window(), WM_TOAST, 0, 0) };
}

fn toast_window() -> HWND { unsafe { FindWindowW(wide(TOAST_CLASS).as_ptr(), std::ptr::null()) } }

unsafe fn create_toast(inst: HINSTANCE) {
    let class = wide(TOAST_CLASS);
    let mut wc: WNDCLASSW = std::mem::zeroed();
    wc.lpfnWndProc = Some(toast_proc);
    wc.hInstance = inst;
    wc.lpszClassName = class.as_ptr();
    RegisterClassW(&wc);
    let style = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
    let h = CreateWindowExW(style, class.as_ptr(), std::ptr::null(), WS_POPUP, 0, 0, 1, 1,
        std::ptr::null_mut(), std::ptr::null_mut(), inst, std::ptr::null());
    SetLayeredWindowAttributes(h, 0, 240, LWA_ALPHA);
}

fn toast_font(size: i32, weight: i32) -> HFONT {
    unsafe { CreateFontW(-size, 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET as _, 0, 0, CLEARTYPE_QUALITY as _, 0,
        wide("Segoe UI").as_ptr()) }
}

unsafe fn show_toast() {
    let h = toast_window();
    // На тому екрані, де гра.
    let mut mi: MONITORINFO = std::mem::zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTOPRIMARY), &mut mi);
    let r = mi.rcMonitor;
    SetWindowPos(h, HWND_TOPMOST, r.left, r.top, 1, 1, SWP_NOACTIVATE);
    let px = |v: i32| v * GetDpiForWindow(h).max(96) as i32 / 96;

    let name = wide(&TOAST.lock().unwrap().1);
    let dc = GetDC(h);
    let font = toast_font(px(24), 600);
    let old = SelectObject(dc, font);
    let mut size = SIZE { cx: 0, cy: 0 };
    GetTextExtentPoint32W(dc, name.as_ptr(), name.len() as i32 - 1, &mut size);
    SelectObject(dc, old);
    DeleteObject(font);
    ReleaseDC(h, dc);

    let w = (size.cx + px(56)).clamp(px(240), (r.right - r.left) * 9 / 10);
    let ht = px(78);
    SetWindowRgn(h, CreateRoundRectRgn(0, 0, w + 1, ht + 1, px(22), px(22)), 1);
    SetWindowPos(h, HWND_TOPMOST, (r.left + r.right - w) / 2, r.top + px(18), w, ht, SWP_NOACTIVATE | SWP_SHOWWINDOW);
    InvalidateRect(h, std::ptr::null(), 1);
    SetTimer(h, 1, TOAST_MS, None);
}

unsafe extern "system" fn toast_proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER => { KillTimer(h, 1); ShowWindow(h, SW_HIDE); }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(h, &mut ps);
            let mut r: RECT = std::mem::zeroed();
            GetClientRect(h, &mut r);
            let px = |v: i32| v * GetDpiForWindow(h).max(96) as i32 / 96;
            let bg = CreateSolidBrush(0x0030_2720); // BGR
            FillRect(dc, &r, bg);
            DeleteObject(bg);
            SetBkMode(dc, TRANSPARENT as _);
            let (title, name) = TOAST.lock().unwrap().clone();
            for (text, size, weight, color, top) in [(title, 15, 400, 0x00BC_B0A4, 10), (name.as_str(), 24, 600, 0x004D_9DFF, 30)] {
                let font = toast_font(px(size), weight);
                let old = SelectObject(dc, font);
                SetTextColor(dc, color);
                let mut t = RECT { left: px(14), top: px(top), right: r.right - px(14), bottom: r.bottom };
                DrawTextW(dc, wide(text).as_ptr(), -1, &mut t, DT_CENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX);
                SelectObject(dc, old);
                DeleteObject(font);
            }
            EndPaint(h, &ps);
        }
        _ => return DefWindowProcW(h, msg, w, l),
    }
    0
}

pub fn start_tray() {
    std::thread::spawn(|| unsafe {
        let class = wide(TRAY_CLASS);
        let inst = GetModuleHandleW(std::ptr::null());
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.lpfnWndProc = Some(tray_proc);
        wc.hInstance = inst;
        wc.lpszClassName = class.as_ptr();
        RegisterClassW(&wc);
        let version = wide(env!("CARGO_PKG_VERSION"));
        let h = CreateWindowExW(0, class.as_ptr(), version.as_ptr(), 0, 0, 0, 0, 0,
            std::ptr::null_mut(), std::ptr::null_mut(), inst, std::ptr::null());
        add_tray(h);
        create_toast(inst);
        draw::init();
        keyboard::create(inst);
        panel::create(inst);
        monitor::create(inst);
        let mut m: MSG = std::mem::zeroed();
        while GetMessageW(&mut m, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xinput_round_trip() {
        for b in 0..16u16 {
            let bits = 1 << b;
            if bits & 0x0C00 != 0 { continue; } // Guide і зарезервований біт
            let x = to_x(&from_x(&XState { buttons: bits, lx: 32767, rt: 255, ..Default::default() }));
            assert_eq!((x.buttons.raw, x.thumb_lx, x.right_trigger), (bits, 32767, 255));
        }
    }

    #[test]
    fn vibration_levels() {
        assert_eq!([3, 2, 1, 0].map(|l| soften(255, l)), [65535, 42597, 22937, 0]);
    }

    #[test]
    fn mouse_fractions_accumulate() {
        let mut a = 0.0;
        assert_eq!((0..10).map(|_| { a += 0.25; take(&mut a) }).sum::<i32>(), 2);
        a = -1.5;
        assert_eq!((take(&mut a), a), (-1, -0.5));
    }

    /// Справжній SendInput: клавіша має опинитися в стані системи й зникнути звідти.
    /// Беремо мультимедійну: Wine не переводить скан-коди у віртуальні клавіші.
    #[test]
    fn keys_are_pressed_and_released() {
        let mut b = Backend::new();
        let key = crate::keys::find("Гучність -").unwrap();
        let down = || unsafe { GetAsyncKeyState(key.vk as i32) as u16 & 0x8000 != 0 };
        b.apply(&Output { keys: vec![key], ..Default::default() });
        std::thread::sleep(Duration::from_millis(100));
        assert!(down());
        b.apply(&Output::default());
        std::thread::sleep(Duration::from_millis(100));
        assert!(!down());
    }
}

#[cfg(test)]
mod autostart_tests {
    #[test]
    fn autostart_task_escapes_the_path() {
        let x = super::task_xml(r"C:\A & B\GoPad.exe", r"PC\me");
        assert!(x.contains(r#"<Command>"C:\A &amp; B\GoPad.exe"</Command>"#) && x.contains("HighestAvailable"));
    }
}
