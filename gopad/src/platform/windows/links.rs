//! Wi-Fi (wlanapi) і Bluetooth (Windows.Devices.Enumeration) для Пульта.
use super::hardware::{text, Res};
use super::*;
use crate::links::{tidy, tidy_devices, Dev, LinkCmd, Links, Lock, Net, Prompt};
use std::collections::HashMap;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use windows::core::{Interface, HSTRING, PCWSTR};
use windows::Devices::Enumeration::*;
use windows::Foundation::{Deferral, IPropertyValue, TypedEventHandler};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_ContainerId;
use windows::Win32::Media::Audio::{eAll, IDeviceTopology, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, DEVICE_STATE};
use windows::Win32::Media::KernelStreaming::*;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED, STGM_READ};
use windows::Win32::System::Variant::VT_CLSID;
use windows_sys::core::GUID;
use windows_sys::Win32::NetworkManagement::WiFi::*;

enum Msg { Open(Option<bool>), Do(LinkCmd) }

static TX: Mutex<Option<Sender<Msg>>> = Mutex::new(None);
static LINKS: Mutex<Option<Links>> = Mutex::new(None);

fn edit<R>(f: impl FnOnce(&mut Links) -> R) -> R { f(LINKS.lock().unwrap().get_or_insert_with(Links::default)) }

pub fn snapshot() -> Links { edit(|l| l.clone()) }

/// Мережа, до якої не вийшло підключитися з наявним паролем.
pub fn take_key_request() -> Option<Vec<u8>> { edit(|l| l.ask_key.take()) }

fn post(m: Msg) {
    #[cfg(debug_assertions)]
    if std::env::var_os("GOPAD_DEMO_HW").is_some() { edit(|l| if l.nets.is_empty() { *l = crate::links::demo(); }); return; }
    let mut tx = TX.lock().unwrap();
    let tx = tx.get_or_insert_with(|| {
        let (tx, rx) = channel();
        std::thread::spawn(move || work(rx));
        tx
    });
    let _ = tx.send(m);
}

/// Яку сторінку видно: пошук працює, лише поки її відкрито.
/// true – Wi-Fi, false – Bluetooth.
pub fn open(radio: Option<bool>) { post(Msg::Open(radio)); }

/// Щойно ввімкнений модуль ще кілька секунд нічого не бачить.
pub fn search_soon() {
    std::thread::spawn(|| { std::thread::sleep(Duration::from_millis(2500)); post(Msg::Do(LinkCmd::Search)); });
}

pub fn send(c: LinkCmd) {
    match c {
        // Відповідь чекає потік пристрою, а не черга команд.
        LinkCmd::Answer(yes) => answer(yes, None),
        LinkCmd::Pin(pin) => answer(true, Some(pin)),
        c => {
            edit(|l| l.error = None);
            post(Msg::Do(c));
        }
    }
}

fn fail(e: String) { edit(|l| l.error = Some(e)); }

fn work(rx: std::sync::mpsc::Receiver<Msg>) {
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let mut wifi: Option<Wifi> = None;
    let mut near: Option<Near> = None;
    let mut wanted = false;
    loop {
        let wait = if wifi.is_some() || near.is_some() { Duration::from_millis(1000) } else { Duration::from_secs(3600) };
        match rx.recv_timeout(wait) {
            Ok(Msg::Open(page)) => {
                wanted = page == Some(true);
                edit(|l| l.ask_key = None);
                if wanted && wifi.is_none() {
                    edit(|l| (l.nets, l.error, l.searching) = (vec![], None, true));
                    match Wifi::open() { Ok(w) => wifi = Some(w), Err(e) => { fail(e); edit(|l| l.searching = false) } }
                }
                if page == Some(false) { if near.is_none() { edit(|l| l.error = None); near = start_near(); } } else { near = None; }
            }
            Ok(Msg::Do(c)) => match c {
                LinkCmd::Search if near.is_some() => near = start_near(),
                LinkCmd::Search => if let Some(w) = &mut wifi { w.scan(); },
                LinkCmd::Pair(_) | LinkCmd::Unpair(_) | LinkCmd::Link(..) => { std::thread::spawn(move || device(c)); }
                c => if let Some(w) = &mut wifi { if let Err(e) = w.run(c) { fail(e); } },
            },
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        if let Some(w) = &mut wifi { w.refresh(); }
        // Меню закрили посеред підключення – спершу доводимо його до кінця.
        if !wanted && wifi.as_ref().is_some_and(|w| w.joining.is_none()) { wifi = None; }
    }
}

// ---------- Wi-Fi ----------

/// Остання відповідь Windows на підключення: мережа й причина (0 – вдалося).
static RESULT: Mutex<Option<(Vec<u8>, u32)>> = Mutex::new(None);
static SCANNED: AtomicBool = AtomicBool::new(false);

#[allow(non_upper_case_globals)]
unsafe extern "system" fn notified(d: *mut L2_NOTIFICATION_DATA, _: *mut core::ffi::c_void) {
    let d = &*d;
    if d.NotificationSource != WLAN_NOTIFICATION_SOURCE_ACM { return; }
    match d.NotificationCode as i32 {
        wlan_notification_acm_scan_complete | wlan_notification_acm_scan_fail => SCANNED.store(true, Ordering::SeqCst),
        wlan_notification_acm_connection_complete | wlan_notification_acm_connection_attempt_fail
            if !d.pData.is_null() && d.dwDataSize as usize >= std::mem::offset_of!(WLAN_CONNECTION_NOTIFICATION_DATA, strProfileXml) =>
        {
            let c = d.pData as *const WLAN_CONNECTION_NOTIFICATION_DATA;
            *RESULT.lock().unwrap() = Some((ssid(&(*c).dot11Ssid), (*c).wlanReasonCode));
        }
        _ => {}
    }
}

fn ssid(s: &DOT11_SSID) -> Vec<u8> { s.ucSSID[..(s.uSSIDLength as usize).min(32)].to_vec() }

struct Joining { ssid: Vec<u8>, until: Instant, /// Профіль, створений щойно: невдалий не лишаємо.
    fresh: Option<String>, lock: Lock }

struct Wifi { handle: HANDLE, card: GUID, scan_until: Instant, next_scan: Instant, joining: Option<Joining> }

fn check(code: u32, what: &str) -> Res<()> {
    if code == 0 { Ok(()) } else { Err(format!("{what}: {}", std::io::Error::from_raw_os_error(code as i32))) }
}

const SCAN_EVERY: Duration = Duration::from_secs(20);

impl Wifi {
    fn open() -> Res<Wifi> {
        unsafe {
            let (mut version, mut handle) = (0, std::ptr::null_mut());
            check(WlanOpenHandle(WLAN_API_VERSION_2_0, std::ptr::null(), &mut version, &mut handle), "Служба Wi-Fi не відповідає")?;
            let now = Instant::now();
            let mut w = Wifi { handle, card: std::mem::zeroed(), scan_until: now, next_scan: now, joining: None };
            let mut list = std::ptr::null_mut();
            check(WlanEnumInterfaces(handle, std::ptr::null(), &mut list), "Не вдалося знайти модуль Wi-Fi")?;
            let card = ((*list).dwNumberOfItems > 0).then(|| (*list).InterfaceInfo[0].InterfaceGuid);
            WlanFreeMemory(list as _);
            w.card = card.ok_or("Модуля Wi-Fi не знайдено")?;
            WlanRegisterNotification(handle, WLAN_NOTIFICATION_SOURCE_ACM, 1, Some(notified), std::ptr::null(), std::ptr::null(), std::ptr::null_mut());
            Ok(w)
        }
    }

    fn scan(&mut self) {
        SCANNED.store(false, Ordering::SeqCst);
        let now = Instant::now();
        let ok = unsafe { WlanScan(self.handle, &self.card, std::ptr::null(), std::ptr::null(), std::ptr::null()) } == 0;
        self.scan_until = if ok { now + Duration::from_secs(5) } else { now };
        self.next_scan = now + SCAN_EVERY;
        edit(|l| l.searching = ok);
    }

    fn list(&self) -> Result<Vec<Net>, u32> {
        unsafe {
            let mut list = std::ptr::null_mut();
            let r = WlanGetAvailableNetworkList(self.handle, &self.card, 0, std::ptr::null(), &mut list);
            if r != 0 { return Err(r); }
            let all = std::slice::from_raw_parts((*list).Network.as_ptr(), (*list).dwNumberOfItems as usize);
            let nets = all.iter().filter(|n| n.dot11BssType == dot11_BSS_type_infrastructure).map(|n| Net {
                ssid: ssid(&n.dot11Ssid),
                lock: match n.dot11DefaultAuthAlgorithm {
                    DOT11_AUTH_ALGO_OWE => Lock::Owe,
                    DOT11_AUTH_ALGO_80211_OPEN if n.bSecurityEnabled == 0 => Lock::Open,
                    DOT11_AUTH_ALGO_WPA_PSK => Lock::Wpa,
                    DOT11_AUTH_ALGO_RSNA_PSK => Lock::Wpa2,
                    DOT11_AUTH_ALGO_WPA3_SAE => Lock::Wpa3,
                    _ => Lock::Other,
                },
                tkip: n.dot11DefaultCipherAlgorithm == DOT11_CIPHER_ALGO_TKIP,
                signal: n.wlanSignalQuality.min(100),
                connected: n.dwFlags & WLAN_AVAILABLE_NETWORK_CONNECTED != 0,
                profile: (n.dwFlags & WLAN_AVAILABLE_NETWORK_HAS_PROFILE != 0).then(|| from_wide(&n.strProfileName)),
            }).collect();
            WlanFreeMemory(list as _);
            Ok(tidy(nets))
        }
    }

    fn find(&self, ssid: &[u8]) -> Res<Net> {
        self.list().ok().and_then(|l| l.into_iter().find(|n| n.ssid == ssid)).ok_or("Мережі вже не видно".into())
    }

    fn run(&mut self, c: LinkCmd) -> Res<()> {
        match c {
            LinkCmd::Join(ssid, key) => self.join(&self.find(&ssid)?, key.as_deref()),
            LinkCmd::Leave => check(unsafe { WlanDisconnect(self.handle, &self.card, std::ptr::null()) }, "Не вдалося відʼєднатися"),
            LinkCmd::Forget(ssid) => { let p = self.find(&ssid)?.profile.ok_or("Мережу не збережено")?; self.forget(&p) }
            _ => Ok(()),
        }
    }

    fn forget(&self, profile: &str) -> Res<()> {
        check(unsafe { WlanDeleteProfile(self.handle, &self.card, wide(profile).as_ptr(), std::ptr::null()) }, "Не вдалося забути мережу")
    }

    fn join(&mut self, n: &Net, key: Option<&str>) -> Res<()> {
        let mut fresh = None;
        let name = match &n.profile {
            Some(p) if key.is_none() => p.clone(),
            old => {
                let (xml, mut why) = (wide(&n.xml(key.unwrap_or(""))), 0);
                let mut set = |flags| unsafe {
                    WlanSetProfile(self.handle, &self.card, flags, xml.as_ptr(), std::ptr::null(), 1, std::ptr::null(), &mut why)
                };
                let mut r = set(0);
                if r == ERROR_ACCESS_DENIED { r = set(WLAN_PROFILE_USER); }
                if r != 0 && why != 0 { return Err(reason(why)); }
                check(r, "Не вдалося зберегти мережу")?;
                if old.is_none() { fresh = Some(n.name()); }
                n.name()
            }
        };
        *RESULT.lock().unwrap() = None;
        let name = wide(&name);
        let p = WLAN_CONNECTION_PARAMETERS { wlanConnectionMode: wlan_connection_mode_profile, strProfile: name.as_ptr(),
            pDot11Ssid: std::ptr::null_mut(), pDesiredBssidList: std::ptr::null_mut(), dot11BssType: dot11_BSS_type_infrastructure, dwFlags: 0 };
        self.joining = Some(Joining { ssid: n.ssid.clone(), until: Instant::now() + Duration::from_secs(25), fresh, lock: n.lock });
        edit(|l| l.busy = Some(n.name()));
        let r = check(unsafe { WlanConnect(self.handle, &self.card, &p, std::ptr::null()) }, "Не вдалося підключитися");
        if r.is_err() { self.joined(Err(String::new())); }
        r
    }

    /// Підключення завершилося; `Err("")` – причину вже показано.
    fn joined(&mut self, r: Res<()>) {
        let Some(j) = self.joining.take() else { return };
        edit(|l| l.busy = None);
        let Err(e) = r else { return };
        if let Some(p) = &j.fresh { let _ = self.forget(p); }
        if e.is_empty() { return; }
        let hint = if j.lock.needs_key() { "Можливо, пароль неправильний. " } else { "" };
        edit(|l| {
            l.error = Some(format!("Не вдалося підключитися. {hint}{e}"));
            if j.lock.needs_key() { l.ask_key = Some(j.ssid); }
        });
    }

    fn refresh(&mut self) {
        if let Some(j) = &self.joining {
            let result = RESULT.lock().unwrap().take_if(|r| r.0 == j.ssid);
            match result {
                Some((_, 0)) => self.joined(Ok(())),
                Some((_, why)) => self.joined(Err(reason(why))),
                None if Instant::now() > j.until => self.joined(Err("Мережа не відповіла.".into())),
                None => {}
            }
        }
        // Під час підключення пошук лише заважав би.
        if self.joining.is_none() && Instant::now() >= self.next_scan { self.scan(); }
        let done = SCANNED.load(Ordering::SeqCst) || Instant::now() > self.scan_until;
        let nets = self.list();
        edit(|l| {
            if done { l.searching = false; }
            l.denied = matches!(nets, Err(ERROR_ACCESS_DENIED));
            l.nets = nets.unwrap_or_default();
        });
    }
}

impl Drop for Wifi { fn drop(&mut self) { unsafe { WlanCloseHandle(self.handle, std::ptr::null()) }; edit(|l| l.busy = None); } }

fn reason(code: u32) -> String {
    let mut b = [0u16; 256];
    unsafe { WlanReasonCodeToString(code, b.len() as u32, b.as_mut_ptr(), std::ptr::null()) };
    let t = from_wide(&b);
    if t.is_empty() { format!("Причина {code:X}") } else { t }
}

// ---------- Bluetooth: пошук ----------

/// Звичайні пристрої та Low Energy, спарені й нові.
const FILTER: &str = "System.Devices.Aep.ProtocolId:=\"{e0cbf06c-cd8b-4647-bb8a-263b43f0f974}\" OR System.Devices.Aep.ProtocolId:=\"{bb7bb05e-5972-42b5-94fc-76eaa7084d49}\"";
const PAIRED: &str = "System.Devices.Aep.IsPaired";
const CONNECTED: &str = "System.Devices.Aep.IsConnected";
const CLASS: &str = "System.Devices.Aep.Bluetooth.Cod.Major";
const CONTAINER: &str = "System.Devices.Aep.ContainerId";

struct Near(DeviceWatcher);
impl Drop for Near { fn drop(&mut self) { let _ = self.0.Stop(); edit(|l| l.searching = false); } }

type Props = windows_collections::IMapView<HSTRING, windows::core::IInspectable>;

fn absorb(d: &mut Dev, p: windows::core::Result<Props>) {
    let Ok(p) = p else { return };
    let get = |n: &str| p.Lookup(&HSTRING::from(n)).ok()?.cast::<IPropertyValue>().ok();
    if let Some(v) = get(PAIRED).and_then(|v| v.GetBoolean().ok()) { d.paired = v; }
    if let Some(v) = get(CONNECTED).and_then(|v| v.GetBoolean().ok()) { d.connected = v; }
    if let Some(v) = get(CLASS).and_then(|v| v.GetUInt32().or_else(|_| v.GetUInt16().map(u32::from)).or_else(|_| v.GetUInt8().map(u32::from)).ok()) { d.class = v; }
    if let Some(v) = get(CONTAINER).and_then(|v| v.GetGuid().ok()) { d.container = v.to_u128(); }
}

fn start_near() -> Option<Near> {
    match search() { Ok(n) => Some(n), Err(e) => { fail(format!("Пошук Bluetooth: {}", text(e))); None } }
}

fn search() -> windows::core::Result<Near> {
    let names: Vec<HSTRING> = [PAIRED, CONNECTED, CLASS, CONTAINER].map(HSTRING::from).to_vec();
    let w = DeviceInformation::CreateWatcherWithKindAqsFilterAndAdditionalProperties(&HSTRING::from(FILTER),
        &windows_collections::IIterable::from(names), DeviceInformationKind::AssociationEndpoint)?;
    // Кожен пошук має власний список, тож запізнілі події старого новому не шкодять.
    let all: Arc<Mutex<HashMap<String, Dev>>> = Default::default();
    let id = w.as_raw() as usize;
    CURRENT.store(id, Ordering::SeqCst);
    let change = move |all: &Mutex<HashMap<String, Dev>>, f: &dyn Fn(&mut HashMap<String, Dev>)| {
        let mut m = all.lock().unwrap();
        f(&mut m);
        if CURRENT.load(Ordering::SeqCst) == id { edit(|l| l.devs = tidy_devices(m.values())); }
    };
    let a = all.clone();
    w.Added(&TypedEventHandler::<DeviceWatcher, DeviceInformation>::new(move |_, i| {
        if let Some(i) = i.as_ref() {
            let mut d = Dev { id: i.Id()?.to_string(), name: i.Name()?.to_string(), ..Default::default() };
            absorb(&mut d, i.Properties());
            change(&a, &|m| { m.insert(d.id.clone(), d.clone()); });
        }
        Ok(())
    }))?;
    let a = all.clone();
    w.Updated(&TypedEventHandler::<DeviceWatcher, DeviceInformationUpdate>::new(move |_, i| {
        if let Some(i) = i.as_ref() {
            let id = i.Id()?.to_string();
            change(&a, &|m| if let Some(d) = m.get_mut(&id) { absorb(d, i.Properties()); });
        }
        Ok(())
    }))?;
    let a = all.clone();
    w.Removed(&TypedEventHandler::<DeviceWatcher, DeviceInformationUpdate>::new(move |_, i| {
        if let Some(i) = i.as_ref() { let id = i.Id()?.to_string(); change(&a, &|m| { m.remove(&id); }); }
        Ok(())
    }))?;
    w.EnumerationCompleted(&TypedEventHandler::<DeviceWatcher, windows::core::IInspectable>::new(move |_, _| {
        if CURRENT.load(Ordering::SeqCst) == id { edit(|l| l.searching = false); }
        Ok(())
    }))?;
    edit(|l| (l.searching, l.devs) = (true, vec![]));
    w.Start()?;
    Ok(Near(w))
}

static CURRENT: AtomicUsize = AtomicUsize::new(0);

// ---------- Bluetooth: пара й звʼязок ----------

struct Waiting { args: DevicePairingRequestedEventArgs, hold: Deferral }

/// Запит пристрою, який чекає на відповідь людини.
static WAITING: Mutex<Option<Waiting>> = Mutex::new(None);

fn answer(yes: bool, pin: Option<String>) {
    edit(|l| l.prompt = None);
    let Some(w) = WAITING.lock().unwrap().take() else { return };
    if yes {
        let _ = match pin { Some(p) => w.args.AcceptWithPin(&HSTRING::from(p)), None => w.args.Accept() };
    }
    let _ = w.hold.Complete();
}

fn device(c: LinkCmd) {
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let id = match &c { LinkCmd::Pair(i) | LinkCmd::Unpair(i) | LinkCmd::Link(i, _) => i.clone(), _ => return };
    // Одна дія за раз: дві пари водночас Bluetooth не вміє.
    if !edit(|l| l.busy.is_none() && { l.busy = Some(id.clone()); true }) { return; }
    let r = match c {
        LinkCmd::Pair(_) => pair(&id),
        LinkCmd::Unpair(_) => unpair(&id),
        LinkCmd::Link(_, on) => link(&id, on),
        _ => Ok(()),
    };
    answer(false, None);
    edit(|l| { l.busy = None; if let Err(e) = r { l.error = Some(e); } });
}

fn info(id: &str) -> Res<DeviceInformation> {
    DeviceInformation::CreateFromIdAsync(&HSTRING::from(id)).and_then(|a| a.join()).map_err(text)
}

fn pair(id: &str) -> Res<()> {
    let run = || -> windows::core::Result<DevicePairingResultStatus> {
        let custom = DeviceInformation::CreateFromIdAsync(&HSTRING::from(id))?.join()?.Pairing()?.Custom()?;
        custom.PairingRequested(&TypedEventHandler::<DeviceInformationCustomPairing, DevicePairingRequestedEventArgs>::new(|_, a| {
            let Some(a) = a.as_ref() else { return Ok(()) };
            let kind = a.PairingKind()?;
            // Людина вже вибрала цей пристрій у списку, тож без коду перепитувати нема чого.
            if kind == DevicePairingKinds::ConfirmOnly { return a.Accept(); }
            if kind == DevicePairingKinds::DisplayPin {
                let pin = a.Pin()?.to_string();
                edit(|l| l.prompt = Some(Prompt::Show(pin)));
                return a.Accept();
            }
            let prompt = if kind == DevicePairingKinds::ConfirmPinMatch { Prompt::Match(a.Pin()?.to_string()) } else { Prompt::Enter };
            *WAITING.lock().unwrap() = Some(Waiting { args: a.clone(), hold: a.GetDeferral()? });
            edit(|l| l.prompt = Some(prompt));
            Ok(())
        }))?;
        let kinds = DevicePairingKinds::ConfirmOnly | DevicePairingKinds::DisplayPin | DevicePairingKinds::ProvidePin | DevicePairingKinds::ConfirmPinMatch;
        custom.PairAsync(kinds)?.join()?.Status()
    };
    match run().map_err(text)? {
        DevicePairingResultStatus::Paired | DevicePairingResultStatus::AlreadyPaired => Ok(()),
        DevicePairingResultStatus::PairingCanceled | DevicePairingResultStatus::RejectedByHandler => Err("Підключення скасовано".into()),
        DevicePairingResultStatus::AuthenticationFailure => Err("Код не підійшов".into()),
        s => Err(format!("Пристрій не відповів. Увімкніть на ньому режим зʼєднання і спробуйте ще раз ({})", s.0)),
    }
}

fn unpair(id: &str) -> Res<()> {
    let s = info(id)?.Pairing().and_then(|p| p.UnpairAsync()).and_then(|a| a.join()).and_then(|r| r.Status()).map_err(text)?;
    if s == DeviceUnpairingResultStatus::Unpaired || s == DeviceUnpairingResultStatus::AlreadyUnpaired { Ok(()) }
    else { Err("Windows не вдалося видалити пристрій".into()) }
}

/// Загальної команди «підключити» Windows не має; для звуку це робить драйвер Bluetooth.
fn link(id: &str, on: bool) -> Res<()> {
    let container = edit(|l| l.devs.iter().find(|d| d.id == id).map(|d| d.container)).unwrap_or(0);
    let id = if on { KSPROPERTY_ONESHOT_RECONNECT } else { KSPROPERTY_ONESHOT_DISCONNECT };
    let mut done = false;
    let mut run = || -> windows::core::Result<()> {
        unsafe {
            let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            // Відʼєднані навушники теж потрібні, тож беремо пристрої в будь-якому стані.
            let list = all.EnumAudioEndpoints(eAll, DEVICE_STATE(0xF))?;
            for i in 0..list.GetCount()? {
                let mut one = || -> windows::core::Result<()> {
                    let d: IMMDevice = list.Item(i)?;
                    if container_of(&d)? != container { return Ok(()); }
                    let port = d.Activate::<IDeviceTopology>(CLSCTX_ALL, None)?.GetConnector(0)?.GetDeviceIdConnectedTo()?;
                    let next = all.GetDevice(PCWSTR(port.0));
                    CoTaskMemFree(Some(port.0 as _));
                    let ks: IKsControl = next?.Activate(CLSCTX_ALL, None)?;
                    let p = KSIDENTIFIER { Anonymous: KSIDENTIFIER_0 { Anonymous: KSIDENTIFIER_0_0 { Set: KSPROPSETID_BtAudio, Id: id.0 as u32, Flags: KSPROPERTY_TYPE_GET } } };
                    ks.KsProperty(&p, size_of::<KSIDENTIFIER>() as u32, std::ptr::null_mut(), 0, &mut 0)?;
                    done = true;
                    Ok(())
                };
                let _ = one(); // пристрій без звуку Bluetooth – не помилка
            }
            Ok(())
        }
    };
    if container != 0 { run().map_err(text)?; }
    if !done { return Err(if on { "Цей пристрій підключається сам: увімкніть його поруч із приставкою" } else { "Цей пристрій можна лише вимкнути або видалити" }.into()); }
    // Команда лише починає підключення.
    for _ in 0..16 {
        std::thread::sleep(Duration::from_millis(500));
        if edit(|l| l.devs.iter().any(|d| d.container == container && d.connected == on)) { return Ok(()); }
    }
    if on { Err("Пристрій не відповів. Перевірте, чи його ввімкнено".into()) } else { Ok(()) }
}

unsafe fn container_of(d: &IMMDevice) -> windows::core::Result<u128> {
    let v = d.OpenPropertyStore(STGM_READ)?.GetValue(&PKEY_Device_ContainerId)?;
    let v = &v.Anonymous.Anonymous;
    Ok(if v.vt == VT_CLSID && !v.Anonymous.puuid.is_null() { (*v.Anonymous.puuid).to_u128() } else { 0 })
}
