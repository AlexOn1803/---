//! Клавіатура GoPad замість стандартної: стежимо за дотиками й дивимося, чи курсор опинився в полі введення.
//!
//! Поле визначає UI Automation. Стандартну клавіатуру Windows вимкнено її ж налаштуванням, а якщо вона
//! все одно зʼявилася – ховаємо її та відкриваємо свою. Браузери (Chromium, Firefox) показують її самі, не
//! зважаючи на налаштування, тож на час дотику її вікно стає прозорим: інакше воно встигало б блимнути.
use super::*;
use std::sync::mpsc::{channel, Receiver, Sender};
use windows::core::{Interface, GUID, IUnknown};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Shell::{FrameworkInputPane, IFrameworkInputPane};
use windows_sys::Win32::Devices::HumanInterfaceDevice::*;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::UI::Input::*;

// ---------- налаштування Windows ----------

const TIP: &str = r"Software\Microsoft\TabletTip\1.7";
const OWN: &str = r"Software\GoPad";
/// 0 – не відкривати клавіатуру дотиком: нова назва параметра й стара.
const VALUES: [&str; 2] = ["TouchKeyboardTapInvoke", "EnableDesktopModeAutoInvoke"];
/// Так запамʼятовуємо, що параметра не було.
const ABSENT: u32 = u32::MAX;

fn reg_get(key: &str, name: &str) -> Option<u32> {
    let (mut v, mut n) = (0u32, 4u32);
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, wide(key).as_ptr(), wide(name).as_ptr(), RRF_RT_REG_DWORD, std::ptr::null_mut(), &mut v as *mut u32 as _, &mut n) };
    (r == 0).then_some(v)
}
fn reg_set(key: &str, name: &str, v: u32) {
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, wide(key).as_ptr(), wide(name).as_ptr(), REG_DWORD, &v as *const u32 as _, 4) };
}
fn reg_delete(key: &str, name: &str) { unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, wide(key).as_ptr(), wide(name).as_ptr()) }; }

/// Вимикає автоматичну клавіатуру Windows або повертає її так, як було.
pub fn quiet_windows_keyboard(quiet: bool) {
    for name in VALUES {
        let kept = reg_get(OWN, name);
        match (quiet, kept) {
            (true, kept) => {
                if kept.is_none() { reg_set(OWN, name, reg_get(TIP, name).unwrap_or(ABSENT)); }
                reg_set(TIP, name, 0);
            }
            (false, Some(old)) => {
                if old == ABSENT { reg_delete(TIP, name) } else { reg_set(TIP, name, old) }
                reg_delete(OWN, name);
            }
            (false, None) => {}
        }
    }
}

// ---------- завіса ----------

/// Вікна стандартної клавіатури, які зараз прозорі, з їхнім справжнім стилем; і доки такими лишаються.
struct Veil { windows: Vec<(usize, isize)>, until: Option<Instant> }
static VEIL: Mutex<Veil> = Mutex::new(Veil { windows: vec![], until: None });
/// Емодзі живуть у тому самому вікні: після їхньої кнопки його не ховаємо.
static EMOJI: Mutex<Option<Instant>> = Mutex::new(None);
/// Вікно в спокої буває приховане системою. Тоді видиме – це вже щось, що відкрила людина.
static RESTS_CLOAKED: AtomicBool = AtomicBool::new(false);

pub fn emoji_opened() {
    *EMOJI.lock().unwrap() = Some(Instant::now());
    std::thread::spawn(unveil);
}

unsafe fn input_windows() -> Vec<HWND> {
    static KNOWN: Mutex<(u32, Vec<usize>)> = Mutex::new((0, vec![]));
    let mut known = KNOWN.lock().unwrap();
    let alive = |h: usize, pid: u32| { let mut p = 0; GetWindowThreadProcessId(h as HWND, &mut p); p == pid };
    if known.1.is_empty() || !known.1.iter().all(|h| alive(*h, known.0)) {
        *known = (0, vec![]);
        let mut h = std::ptr::null_mut();
        // EnumWindows таких вікон не показує.
        for _ in 0..4000 {
            h = FindWindowExW(std::ptr::null_mut(), h, wide("Windows.UI.Core.CoreWindow").as_ptr(), std::ptr::null());
            if h.is_null() { break; }
            if exe_of(h).as_deref() == Some("textinputhost.exe") {
                GetWindowThreadProcessId(h, &mut known.0);
                known.1.push(h as usize);
            }
        }
    }
    known.1.iter().map(|h| *h as HWND).collect()
}

unsafe fn cloaked(h: HWND) -> bool {
    let mut v = 0u32;
    let r = windows_sys::Win32::Graphics::Dwm::DwmGetWindowAttribute(h, windows_sys::Win32::Graphics::Dwm::DWMWA_CLOAKED as _, &mut v as *mut u32 as _, 4);
    r == 0 && v != 0
}

const CLEAR: isize = (WS_EX_LAYERED | WS_EX_TRANSPARENT) as isize;

/// Робить вікна прозорими; дотики крізь них проходять. Чуже вікно може відповідати довго (його програма
/// спить), тож інші потоки на завісу ніколи не чекають.
unsafe fn veil(windows: &[HWND], time: Duration) {
    let Ok(mut v) = VEIL.try_lock() else { return };
    for h in windows {
        if v.windows.iter().any(|w| w.0 == *h as usize) { continue; }
        let old = GetWindowLongPtrW(*h, GWL_EXSTYLE);
        SetWindowLongPtrW(*h, GWL_EXSTYLE, old | CLEAR);
        if SetLayeredWindowAttributes(*h, 0, 0, LWA_ALPHA) != 0 { v.windows.push((*h as usize, old)); } else { SetWindowLongPtrW(*h, GWL_EXSTYLE, old); }
    }
    let until = Instant::now() + time;
    if !v.windows.is_empty() { v.until = Some(v.until.map_or(until, |u| u.max(until))); }
}

/// Повертає вікнам звичайний вигляд.
pub fn unveil() {
    let Ok(mut v) = VEIL.try_lock() else { return };
    v.until = None;
    for (h, old) in v.windows.drain(..) {
        unsafe {
            SetLayeredWindowAttributes(h as HWND, 0, 255, LWA_ALPHA);
            SetWindowLongPtrW(h as HWND, GWL_EXSTYLE, old);
        }
    }
}

/// Після збою вікно могло лишитися прозорим.
unsafe fn repair() {
    for h in input_windows() {
        let (mut alpha, mut flags) = (255, 0);
        let style = GetWindowLongPtrW(h, GWL_EXSTYLE);
        if style & CLEAR == CLEAR && GetLayeredWindowAttributes(h, std::ptr::null_mut(), &mut alpha, &mut flags) != 0 && alpha == 0 {
            SetLayeredWindowAttributes(h, 0, 255, LWA_ALPHA);
            SetWindowLongPtrW(h, GWL_EXSTYLE, style & !CLEAR);
        }
    }
}

/// Палець щойно торкнувся екрана: клавіатура Windows може зʼявитися за мить після того, як його заберуть.
unsafe fn touched(at: (f32, f32)) {
    if place(at).is_some_and(|p| is_own(WindowFromPoint(p))) { return; }
    let veiled = || VEIL.try_lock().map_or(true, |v| v.until.is_some());
    if !veiled() {
        if !crate::runtime::shared().is_some_and(|s| s.config.lock().unwrap().auto_keyboard) { return; }
        if EMOJI.lock().unwrap().is_some_and(|t| t.elapsed() < Duration::from_secs(60)) { return; }
    }
    let all = input_windows();
    let hidden = all.iter().all(|h| cloaked(*h));
    if hidden { RESTS_CLOAKED.store(true, Ordering::SeqCst); }
    else if RESTS_CLOAKED.load(Ordering::SeqCst) && !veiled() { return; }
    veil(&all, VEIL_TIME);
}

const VEIL_TIME: Duration = Duration::from_millis(2500);

// ---------- дотики ----------

/// Один палець у звіті сенсорного екрана.
struct Finger { link: u16, x: (i32, i32), y: (i32, i32) }
struct Screen { data: Vec<u64>, fingers: Vec<Finger> }

#[derive(Default)]
struct Touch { start: Option<(Instant, f32, f32)>, last: (f32, f32), spoiled: bool }

const MOVED: f32 = 0.02;

impl Touch {
    /// Пальці на екрані (частки ширини й висоти); повертає місце короткого дотику, коли палець відпустили.
    fn step(&mut self, now: Instant, fingers: &[(f32, f32)]) -> Option<(f32, f32)> {
        match (fingers, self.start) {
            ([], None) => None,
            ([], Some((at, ..))) => {
                let tap = !self.spoiled && now - at < Duration::from_millis(600);
                let last = self.last;
                *self = Touch::default();
                tap.then_some(last)
            }
            ([p, ..], None) => { *self = Touch { start: Some((now, p.0, p.1)), last: *p, spoiled: fingers.len() > 1 }; None }
            ([p, ..], Some((_, x, y))) => {
                if fingers.len() > 1 || (p.0 - x).abs() > MOVED || (p.1 - y).abs() > MOVED { self.spoiled = true; }
                self.last = *p;
                None
            }
        }
    }
}

unsafe fn screen(device: HANDLE) -> Option<Screen> {
    let mut n = 0;
    GetRawInputDeviceInfoW(device, RIDI_PREPARSEDDATA, std::ptr::null_mut(), &mut n);
    let mut data = vec![0u64; (n as usize).div_ceil(8)];
    if n == 0 || GetRawInputDeviceInfoW(device, RIDI_PREPARSEDDATA, data.as_mut_ptr() as _, &mut n) as i32 <= 0 { return None; }
    let p = data.as_ptr() as PHIDP_PREPARSED_DATA;
    let mut caps: HIDP_CAPS = std::mem::zeroed();
    if HidP_GetCaps(p, &mut caps) != HIDP_STATUS_SUCCESS { return None; }
    let mut n = caps.NumberInputValueCaps;
    let mut all = vec![std::mem::zeroed::<HIDP_VALUE_CAPS>(); n as usize];
    if HidP_GetValueCaps(HidP_Input, all.as_mut_ptr(), &mut n, p) != HIDP_STATUS_SUCCESS { return None; }
    let find = |link: u16, usage: u16| all.iter().find(|c| {
        let u = if c.IsRange != 0 { c.Anonymous.Range.UsageMin } else { c.Anonymous.NotRange.Usage };
        c.LinkCollection == link && c.UsagePage == 1 && u == usage && c.LogicalMax > c.LogicalMin
    }).map(|c| (c.LogicalMin, c.LogicalMax));
    let mut links: Vec<u16> = all.iter().map(|c| c.LinkCollection).collect();
    links.sort();
    links.dedup();
    let fingers: Vec<_> = links.into_iter().filter_map(|link| Some(Finger { link, x: find(link, 0x30)?, y: find(link, 0x31)? })).collect();
    (!fingers.is_empty()).then_some(Screen { data, fingers })
}

impl Screen {
    unsafe fn read(&self, report: &mut [u8]) -> Vec<(f32, f32)> {
        let p = self.data.as_ptr() as PHIDP_PREPARSED_DATA;
        let (r, n) = (report.as_mut_ptr(), report.len() as u32);
        self.fingers.iter().filter_map(|f| {
            let (mut on, mut count) = ([0u16; 16], 16);
            if HidP_GetUsages(HidP_Input, 0x0D, f.link, on.as_mut_ptr(), &mut count, p, r as _, n) != HIDP_STATUS_SUCCESS { return None; }
            if !on[..count as usize].contains(&0x42) { return None; } // палець торкається скла
            let get = |usage, (min, max): (i32, i32)| {
                let mut v = 0;
                (HidP_GetUsageValue(HidP_Input, 1, f.link, usage, &mut v, p, r as _, n) == HIDP_STATUS_SUCCESS)
                    .then(|| (v as i32 - min) as f32 / (max - min) as f32)
            };
            Some((get(0x30, f.x)?, get(0x31, f.y)?))
        }).collect()
    }
}

struct Watcher { screens: std::collections::HashMap<usize, Option<Screen>>, touch: Touch, tx: Sender<(f32, f32)> }

thread_local!(static WATCHER: std::cell::RefCell<Option<Watcher>> = const { std::cell::RefCell::new(None) });

unsafe extern "system" fn proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if msg == WM_TIMER {
        if VEIL.try_lock().is_ok_and(|v| v.until.is_some_and(|u| Instant::now() > u)) { unveil(); }
        return 0;
    }
    if msg == WM_INPUT {
        let mut n = 0;
        let head = size_of::<RAWINPUTHEADER>() as u32;
        GetRawInputData(l as HRAWINPUT, RID_INPUT, std::ptr::null_mut(), &mut n, head);
        let mut b = vec![0u64; (n as usize).div_ceil(8)];
        if n > 0 && GetRawInputData(l as HRAWINPUT, RID_INPUT, b.as_mut_ptr() as _, &mut n, head) == n {
            let raw = b.as_mut_ptr() as *mut RAWINPUT;
            if (*raw).header.dwType == RIM_TYPEHID {
                let hid = &mut (*raw).data.hid;
                let (size, count, device) = (hid.dwSizeHid as usize, hid.dwCount as usize, (*raw).header.hDevice);
                let first = std::ptr::addr_of_mut!((*raw).data.hid.bRawData) as *mut u8;
                let offset = first as usize - raw as usize;
                if size > 0 && offset + size * count <= n as usize {
                    WATCHER.with(|w| if let Some(w) = w.borrow_mut().as_mut() {
                        let s = w.screens.entry(device as usize).or_insert_with(|| screen(device));
                        let Some(s) = s else { return };
                        for i in 0..count {
                            let fingers = s.read(std::slice::from_raw_parts_mut(first.add(i * size), size));
                            if let (Some(p), None) = (fingers.first(), w.touch.start) { touched(*p); }
                            if let Some(tap) = w.touch.step(Instant::now(), &fingers) { let _ = w.tx.send(tap); }
                        }
                    });
                }
            }
        }
    }
    DefWindowProcW(h, msg, w, l)
}

pub fn start() {
    let (tx, rx) = channel();
    std::thread::spawn(move || judge(rx));
    std::thread::spawn(move || unsafe {
        WATCHER.with(|w| *w.borrow_mut() = Some(Watcher { screens: Default::default(), touch: Touch::default(), tx }));
        let class = wide("GoPadTouch");
        let inst = GetModuleHandleW(std::ptr::null());
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.lpfnWndProc = Some(proc);
        wc.hInstance = inst;
        wc.lpszClassName = class.as_ptr();
        RegisterClassW(&wc);
        let h = CreateWindowExW(0, class.as_ptr(), std::ptr::null(), 0, 0, 0, 0, 0, HWND_MESSAGE, std::ptr::null_mut(), inst, std::ptr::null());
        // Звіти сенсорного екрана, хоч би яке вікно було попереду.
        let d = RAWINPUTDEVICE { usUsagePage: 0x0D, usUsage: 0x04, dwFlags: RIDEV_INPUTSINK, hwndTarget: h };
        if RegisterRawInputDevices(&d, 1, size_of::<RAWINPUTDEVICE>() as u32) == 0 { note("дотики недоступні".into()); }
        repair();
        SetTimer(h, 1, 250, None);
        let mut m: MSG = std::mem::zeroed();
        while GetMessageW(&mut m, std::ptr::null_mut(), 0, 0) > 0 { DispatchMessageW(&m); }
    });
}

// ---------- поле введення ----------

static NOTE: Mutex<String> = Mutex::new(String::new());
fn note(s: String) { *NOTE.lock().unwrap() = s; }
/// Що вийшло з останнім дотиком: для звіту.
pub fn last_touch() -> String { NOTE.lock().unwrap().clone() }

struct Found { editable: bool, rect: RECT, what: String }

/// Чи можна друкувати: вид елемента, програма, поле лише для читання (None – не каже), чи є текст.
#[allow(non_upper_case_globals)]
fn can_type(kind: UIA_CONTROLTYPE_ID, framework: &str, read_only: Option<bool>, text: bool) -> bool {
    let web = ["Chrome", "Gecko"].contains(&framework);
    match kind {
        UIA_EditControlTypeId => read_only != Some(true),
        // Список без введення тексту не має.
        UIA_ComboBoxControlTypeId => read_only == Some(false) && text,
        // Сама вебсторінка – теж «документ», але друкувати в ній не можна.
        UIA_DocumentControlTypeId => !web && read_only == Some(false),
        UIA_GroupControlTypeId | UIA_CustomControlTypeId => read_only == Some(false) && text,
        _ => false,
    }
}

unsafe fn focused(ui: &IUIAutomation) -> windows::core::Result<Found> {
    let e = ui.GetFocusedElement()?;
    let (kind, r) = (e.CurrentControlType()?, e.CurrentBoundingRectangle()?);
    let framework = e.CurrentFrameworkId().map(|f| f.to_string()).unwrap_or_default();
    let read_only = e.GetCurrentPattern(UIA_ValuePatternId).and_then(|p| p.cast::<IUIAutomationValuePattern>()).and_then(|p| p.CurrentIsReadOnly()).ok().map(|b| b.as_bool());
    let text = e.GetCurrentPattern(UIA_TextPatternId).is_ok();
    Ok(Found { editable: can_type(kind, &framework, read_only, text), rect: RECT { left: r.left, top: r.top, right: r.right, bottom: r.bottom },
        what: format!("{framework} {} {} {}", kind.0, read_only.map_or("-", |r| if r { "r" } else { "w" }), if text { "t" } else { "-" }) })
}

/// Ховає стандартну клавіатуру, якщо вона на екрані. Каже, чи була.
unsafe fn dismiss(pane: &IFrameworkInputPane) -> bool {
    let shown = shown(pane);
    if shown {
        // Завіса лишається, доки клавіатура зникає.
        veil(&input_windows(), Duration::from_millis(1500));
        toggle_windows_keyboard();
    }
    shown
}

unsafe fn shown(pane: &IFrameworkInputPane) -> bool { pane.Location().is_ok_and(|r| r.right > r.left && r.bottom > r.top) }

unsafe fn toggle_windows_keyboard() {
    // ITipInvocation::Toggle – єдиний спосіб сховати її ззовні.
    const TIP_CLASS: GUID = GUID::from_u128(0x4ce576fa_83dc_4f88_951c_9d0782b4e376);
    const TIP_TOGGLE: GUID = GUID::from_u128(0x37c994e7_432b_4834_a2f7_dce1f13b834b);
    let Ok(tip) = CoCreateInstance::<_, IUnknown>(&TIP_CLASS, None, CLSCTX_ALL) else { return };
    let mut p = std::ptr::null_mut();
    if tip.query(&TIP_TOGGLE, &mut p).is_ok() && !p.is_null() {
        let t = IUnknown::from_raw(p);
        let table = *(t.as_raw() as *const *const unsafe extern "system" fn(*mut core::ffi::c_void, HWND) -> i32);
        (*table.add(3))(t.as_raw(), GetDesktopWindow());
    }
}

/// Місце дотику в точках екрана. None, коли екран повернуто або їх кілька: тоді воно ненадійне.
unsafe fn place((x, y): (f32, f32)) -> Option<POINT> {
    let mut m: DEVMODEW = std::mem::zeroed();
    m.dmSize = size_of::<DEVMODEW>() as u16;
    if GetSystemMetrics(SM_CMONITORS) != 1 || EnumDisplaySettingsW(std::ptr::null(), ENUM_CURRENT_SETTINGS, &mut m) == 0
        || m.Anonymous1.Anonymous2.dmDisplayOrientation != 0 { return None; }
    Some(POINT { x: (x * GetSystemMetrics(SM_CXSCREEN) as f32) as i32, y: (y * GetSystemMetrics(SM_CYSCREEN) as f32) as i32 })
}

unsafe fn is_own(h: HWND) -> bool {
    let mut pid = 0;
    GetWindowThreadProcessId(h, &mut pid);
    pid == GetCurrentProcessId()
}

fn judge(rx: Receiver<(f32, f32)>) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let mut tools: Option<(IUIAutomation, Option<IFrameworkInputPane>)> = None;
        while let Ok(tap) = rx.recv() {
            // Програма могла підвиснути: старі дотики вже не цікаві.
            let tap = rx.try_iter().last().unwrap_or(tap);
            if !crate::runtime::shared().is_some_and(|s| s.config.lock().unwrap().auto_keyboard) { continue; }
            let at = place(tap);
            let own = match at {
                Some(p) => is_own(WindowFromPoint(p)),
                None => IsWindowVisible(keyboard::window()) != 0 || IsWindowVisible(panel::window()) != 0,
            };
            if own || is_own(GetForegroundWindow()) { continue; }
            if tools.is_none() {
                let Ok(ui) = CoCreateInstance(&CUIAutomation, None, CLSCTX_ALL) else { note("немає UI Automation".into()); continue };
                tools = Some((ui, CoCreateInstance(&FrameworkInputPane, None, CLSCTX_ALL).ok()));
            }
            let Some((ui, pane)) = &mut tools else { continue };
            if look(ui, pane.as_ref(), at) {
                // Windows і далі каже, що клавіатура на екрані: вірити цьому не можна, повертаємо як було.
                std::thread::sleep(Duration::from_millis(700));
                if pane.as_ref().is_some_and(|p| dismiss(p)) {
                    std::thread::sleep(Duration::from_millis(700));
                    if pane.as_ref().is_some_and(|p| shown(p)) { *pane = None; }
                }
            }
        }
    }
}

/// Каже, чи довелося ховати клавіатуру Windows.
unsafe fn look(ui: &IUIAutomation, pane: Option<&IFrameworkInputPane>, at: Option<POINT>) -> bool {
    let start = Instant::now();
    let (mut field, mut last) = (None, None);
    // Браузер на перший запит відповідає не одразу, а клавіатура Windows виїжджає із запізненням.
    for wait in [120, 300, 550, 900, 1300] {
        let mut windows = false;
        // Що швидше її помітити, то менше сторінка встигне посунутися.
        loop {
            windows = windows || pane.is_some_and(|p| dismiss(p));
            let left = Duration::from_millis(wait).saturating_sub(start.elapsed());
            if windows || left.is_zero() { break; }
            std::thread::sleep(left.min(Duration::from_millis(25)));
        }
        if field.is_none() {
            let f = focused(ui).ok();
            let hit = f.as_ref().is_some_and(|f| f.editable && at.is_none_or(|p| {
                p.x >= f.rect.left - 12 && p.x <= f.rect.right + 12 && p.y >= f.rect.top - 12 && p.y <= f.rect.bottom + 12
            }));
            if hit || windows {
                let r = f.as_ref().filter(|f| f.editable).map_or((0, 0), |f| (f.rect.top, f.rect.bottom));
                let pack = |v: i32| v.clamp(0, 0x7FFF) as isize;
                PostMessageW(tray_window(), WM_KEYBOARD, 2, pack(r.0) << 16 | pack(r.1));
                field = Some(windows);
            }
            last = f;
        }
        if windows { break; }
    }
    let what = last.as_ref().map_or("-", |f| &f.what);
    let v = VEIL.try_lock().map_or(0, |v| v.windows.len());
    note(format!("{what}, завіса {v}/{}, {}", input_windows().len(), match field { Some(true) => "поле (Windows)", Some(false) => "поле", None => "не поле" }));
    // Торкнулися поза полем – клавіатуру, що відкрилася сама, вже не треба.
    if field.is_none() && last.is_some_and(|f| !f.editable) { PostMessageW(tray_window(), WM_KEYBOARD, 3, 0); }
    field == Some(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_short_still_touch_is_a_tap() {
        let t0 = Instant::now();
        let at = |ms| t0 + Duration::from_millis(ms);
        let mut t = Touch::default();
        t.step(at(0), &[(0.5, 0.5)]);
        t.step(at(50), &[(0.505, 0.5)]);
        assert_eq!(t.step(at(90), &[]), Some((0.505, 0.5)));
        assert_eq!(t.step(at(95), &[]), None);
        t.step(at(100), &[(0.5, 0.5)]);
        t.step(at(150), &[(0.5, 0.6)]);
        t.step(at(170), &[(0.5, 0.5)]);
        assert_eq!(t.step(at(190), &[]), None); // гортання
        t.step(at(200), &[(0.5, 0.5)]);
        assert_eq!(t.step(at(1200), &[]), None); // довге утримання
        t.step(at(1300), &[(0.5, 0.5)]);
        t.step(at(1310), &[(0.5, 0.5), (0.7, 0.7)]);
        t.step(at(1330), &[(0.5, 0.5)]);
        assert_eq!(t.step(at(1350), &[]), None); // два пальці
    }

    #[test]
    fn text_fields_are_told_from_other_controls() {
        assert!(can_type(UIA_EditControlTypeId, "Chrome", Some(false), true));
        assert!(can_type(UIA_EditControlTypeId, "Win32", None, false));
        assert!(!can_type(UIA_EditControlTypeId, "Chrome", Some(true), true));
        assert!(can_type(UIA_ComboBoxControlTypeId, "Chrome", Some(false), true)); // рядок пошуку Google
        assert!(!can_type(UIA_ComboBoxControlTypeId, "Chrome", Some(false), false)); // звичайний список
        assert!(!can_type(UIA_DocumentControlTypeId, "Chrome", Some(false), true)); // сторінка
        assert!(can_type(UIA_DocumentControlTypeId, "XAML", Some(false), true)); // Блокнот
        assert!(!can_type(UIA_ButtonControlTypeId, "Chrome", None, false));
    }

    #[test]
    fn veil_hides_a_window_and_gives_it_back() {
        unsafe {
            let h = CreateWindowExW(WS_EX_TOOLWINDOW, wide("STATIC").as_ptr(), std::ptr::null(), WS_POPUP, 0, 0, 9, 9,
                std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null());
            let old = GetWindowLongPtrW(h, GWL_EXSTYLE);
            let alpha = || { let (mut a, mut f) = (255, 0); GetLayeredWindowAttributes(h, std::ptr::null_mut(), &mut a, &mut f); a };
            veil(&[h], VEIL_TIME);
            veil(&[h], VEIL_TIME); // другий дотик не має зіпсувати збереженого стилю
            assert_eq!((GetWindowLongPtrW(h, GWL_EXSTYLE) & CLEAR, alpha()), (CLEAR, 0));
            unveil();
            assert_eq!(GetWindowLongPtrW(h, GWL_EXSTYLE), old);
            assert!(VEIL.lock().unwrap().until.is_none());
            DestroyWindow(h);
        }
    }

    #[test]
    fn windows_keyboard_setting_comes_back() {
        reg_set(TIP, VALUES[0], 1);
        reg_delete(TIP, VALUES[1]);
        for n in VALUES { reg_delete(OWN, n); }
        quiet_windows_keyboard(true);
        quiet_windows_keyboard(true); // збій не має зіпсувати збереженого
        assert_eq!(VALUES.map(|n| reg_get(TIP, n)), [Some(0), Some(0)]);
        quiet_windows_keyboard(false);
        assert_eq!(VALUES.map(|n| reg_get(TIP, n)), [Some(1), None]);
        quiet_windows_keyboard(false);
        assert_eq!(reg_get(TIP, VALUES[0]), Some(1));
    }
}
