//! Вікно екранної клавіатури. Не забирає фокус, тож друкує туди, де стоїть курсор.
use super::*;
use crate::osk::{self, Cell, Code, Do, Face, Icon, Latch, Mod, Osk, What};
use std::cell::RefCell;
use windows_sys::Win32::Globalization::{GetLocaleInfoW, LOCALE_SABBREVLANGNAME};
use windows_sys::Win32::Graphics::GdiPlus::*;

const CLASS: &str = "GoPadKeyboard";
const POLL: usize = 1;
const REPEAT: usize = 2;
const MOUSE: u32 = u32::MAX;

// ARGB, у тонах решти програми.
const BACK: u32 = 0xFF14_1820;
const LETTER: u32 = 0xFF3B_4757;
const SPECIAL: u32 = 0xFF28_313D;
const TOUCHED: u32 = 0xFFFF_9D4D;
const ONCE: u32 = 0xFF7A_4E2A;
const TEXT: u32 = 0xFFF2_F5F8;
const MUTED: u32 = 0xFFA4_B0BC;
const HINT: u32 = 0xFF7F_C4FF;
const ON_ACCENT: u32 = 0xFF20_1408;

struct Board {
    osk: Osk,
    cells: Vec<Cell>,
    size: (f32, f32),
    top: bool,
    caps: bool,
    /// Останній стан Caps від системи: потік без фокуса дізнається про зміну із запізненням.
    system_caps: bool,
    layout: HKL,
}

thread_local!(static BOARD: RefCell<Option<Board>> = const { RefCell::new(None) });

/// Доступ до стану. Усередині не можна викликати те, що одразу шле повідомлення вікну.
fn with<R>(f: impl FnOnce(&mut Board) -> R) -> Option<R> {
    BOARD.with(|b| b.try_borrow_mut().ok().and_then(|mut b| b.as_mut().map(f)))
}

fn window() -> HWND { unsafe { FindWindowW(wide(CLASS).as_ptr(), std::ptr::null()) } }

pub unsafe fn create(inst: HINSTANCE) {
    let mut token = 0;
    let input = GdiplusStartupInput { GdiplusVersion: 1, DebugEventCallback: 0, SuppressBackgroundThread: 0, SuppressExternalCodecs: 0 };
    GdiplusStartup(&mut token, &input, std::ptr::null_mut());
    BOARD.with(|b| *b.borrow_mut() = Some(Board { osk: Osk::default(), cells: osk::layout(), size: (1.0, 1.0),
        top: false, caps: false, system_caps: false, layout: std::ptr::null_mut() }));
    let class = wide(CLASS);
    let mut wc: WNDCLASSW = std::mem::zeroed();
    wc.lpfnWndProc = Some(proc);
    wc.hInstance = inst;
    wc.hCursor = LoadCursorW(std::ptr::null_mut(), IDC_ARROW);
    wc.lpszClassName = class.as_ptr();
    RegisterClassW(&wc);
    let h = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, class.as_ptr(),
        std::ptr::null(), WS_POPUP, 0, 0, 1, 1, std::ptr::null_mut(), std::ptr::null_mut(), inst, std::ptr::null());
    SetLayeredWindowAttributes(h, 0, 246, LWA_ALPHA);
}

pub unsafe fn toggle(always_show: bool) {
    let h = window();
    if IsWindowVisible(h) == 0 { show(h) } else if !always_show { hide(h) }
}

unsafe fn show(h: HWND) {
    let caps = GetKeyState(VK_CAPITAL as i32) & 1 != 0;
    let hkl = active_layout();
    with(|b| { b.caps = caps; b.system_caps = caps; b.layout = hkl; });
    place(h);
    SetTimer(h, POLL, 200, None);
}

unsafe fn hide(h: HWND) {
    KillTimer(h, POLL);
    KillTimer(h, REPEAT);
    let ups = with(|b| b.osk.reset()).unwrap_or_default();
    perform(h, ups);
    ShowWindow(h, SW_HIDE);
}

/// На всю ширину екрана, унизу або вгорі, якщо поле введення опинилося під клавіатурою.
unsafe fn place(h: HWND) {
    let mut mi: MONITORINFO = std::mem::zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTOPRIMARY), &mut mi);
    let r = mi.rcMonitor;
    let (w, full) = (r.right - r.left, r.bottom - r.top);
    let ht = (w * 32 / 100).min(full * 55 / 100);
    let top = with(|b| { b.size = (w as f32, ht as f32); b.top }).unwrap_or(false);
    let y = if top { r.top } else { r.bottom - ht };
    SetWindowPos(h, HWND_TOPMOST, r.left, y, w, ht, SWP_NOACTIVATE | SWP_SHOWWINDOW);
    InvalidateRect(h, std::ptr::null(), 0);
}

/// Мова вікна, у якому стоїть курсор.
unsafe fn active_layout() -> HKL {
    let front = GetForegroundWindow();
    let thread = GetWindowThreadProcessId(front, std::ptr::null_mut());
    let mut info: GUITHREADINFO = std::mem::zeroed();
    info.cbSize = size_of::<GUITHREADINFO>() as u32;
    let focus = if GetGUIThreadInfo(thread, &mut info) != 0 && !info.hwndFocus.is_null() { info.hwndFocus } else { front };
    GetKeyboardLayout(GetWindowThreadProcessId(focus, std::ptr::null_mut()))
}

unsafe fn send(keys: &[(Code, bool)]) {
    let ev: Vec<_> = keys.iter()
        .map(|(c, down)| key_input(&Key { name: "", scan: c.scan, ext: c.ext, vk: 0, width: 1.0 }, *down)).collect();
    if !ev.is_empty() { SendInput(ev.len() as u32, ev.as_ptr(), size_of::<INPUT>() as i32); }
}

unsafe fn chord(keys: [Code; 2]) { send(&[(keys[0], true), (keys[1], true), (keys[1], false), (keys[0], false)]) }

unsafe fn perform(h: HWND, all: Vec<Do>) {
    let keys: Vec<_> = all.iter().filter_map(|d| match d {
        Do::Down(c) => Some((*c, true)),
        Do::Up(c) => Some((*c, false)),
        _ => None,
    }).collect();
    send(&keys);
    for d in all {
        match d {
            Do::Lang => chord(osk::LANG),
            Do::Emoji => chord(osk::EMOJI),
            Do::App => toggle_window(),
            Do::Dock => { with(|b| b.top = !b.top); place(h); }
            Do::Close => hide(h),
            _ => {}
        }
    }
}

unsafe fn down(h: HWND, id: u32, x: i32, y: i32) {
    let Some(Some(acts)) = with(|b| {
        let i = osk::hit(&b.cells, x as f32 / b.size.0 * osk::WIDTH, y as f32 / b.size.1 * osk::HEIGHT)?;
        let what = b.cells[i].what;
        if what == What::Key(Code { scan: 0x3A, ext: false }, None) { b.caps = !b.caps; }
        Some(b.osk.press(id, i, what))
    }) else { return };
    perform(h, acts);
    SetTimer(h, REPEAT, 450, None);
    InvalidateRect(h, std::ptr::null(), 0);
}

unsafe fn up(h: HWND, id: u32) {
    KillTimer(h, REPEAT);
    let acts = with(|b| b.osk.release(id)).unwrap_or_default();
    perform(h, acts);
    InvalidateRect(h, std::ptr::null(), 0);
}

unsafe extern "system" fn proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let xy = || (l as i16 as i32, (l >> 16) as i16 as i32);
    let pointer = w as u32 & 0xFFFF;
    match msg {
        WM_MOUSEACTIVATE => return MA_NOACTIVATE as LRESULT,
        WM_POINTERACTIVATE => return PA_NOACTIVATE as LRESULT,
        // Дотики обробляємо самі: так працюють кілька пальців і немає затримки на «правий клік».
        WM_POINTERDOWN => {
            let (x, y) = xy();
            let mut p = POINT { x, y };
            ScreenToClient(h, &mut p);
            down(h, pointer, p.x, p.y);
        }
        WM_POINTERUPDATE => {}
        WM_POINTERUP | WM_POINTERCAPTURECHANGED => up(h, pointer),
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            SetCapture(h);
            let (x, y) = xy();
            down(h, MOUSE, x, y);
        }
        WM_LBUTTONUP => { ReleaseCapture(); }
        WM_CAPTURECHANGED => up(h, MOUSE),
        WM_TIMER if w == REPEAT => {
            let acts = with(|b| b.osk.repeat()).unwrap_or_default();
            if acts.is_empty() { KillTimer(h, REPEAT); } else {
                perform(h, acts);
                SetTimer(h, REPEAT, 40, None);
            }
        }
        WM_TIMER => {
            let (hkl, caps) = (active_layout(), GetKeyState(VK_CAPITAL as i32) & 1 != 0);
            let changed = with(|b| {
                let old = (b.layout, b.caps);
                b.layout = hkl;
                if caps != b.system_caps { b.system_caps = caps; b.caps = caps; }
                old != (b.layout, b.caps)
            });
            if changed == Some(true) { InvalidateRect(h, std::ptr::null(), 0); }
        }
        // Екран повернули або змінили роздільність.
        WM_DISPLAYCHANGE if IsWindowVisible(h) != 0 => place(h),
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(h, &mut ps);
            with(|b| paint(dc, b));
            EndPaint(h, &ps);
        }
        _ => return DefWindowProcW(h, msg, w, l),
    }
    0
}

// ---------- малювання ----------

/// Символ клавіші в мові `hkl`; порожньо, якщо його немає.
unsafe fn symbol(scan: u16, hkl: HKL, shift: bool, caps: bool, altgr: bool) -> String {
    let vk = MapVirtualKeyExW(scan as u32, MAPVK_VSC_TO_VK_EX, hkl);
    let mut state = [0u8; 256];
    if shift { state[VK_SHIFT as usize] = 0x80; }
    if caps { state[VK_CAPITAL as usize] = 1; }
    if altgr { state[VK_CONTROL as usize] = 0x80; state[VK_MENU as usize] = 0x80; }
    let mut buf = [0u16; 8];
    // 4 – не чіпати стан «мертвих» клавіш справжньої клавіатури.
    let n = ToUnicodeEx(vk, scan as u32, state.as_ptr(), buf.as_mut_ptr(), 7, 4, hkl);
    let len = if n < 0 { 1 } else { n as usize };
    String::from_utf16_lossy(&buf[..len.min(7)]).chars().filter(|c| !c.is_control() && !c.is_whitespace()).collect()
}

unsafe fn language(hkl: HKL) -> String {
    let id = hkl as usize as u32 & 0xFFFF;
    match id & 0x3FF {
        0x22 => "УКР".into(),
        0x09 => "ENG".into(),
        _ => {
            let mut b = [0u16; 16];
            GetLocaleInfoW(id, LOCALE_SABBREVLANGNAME, b.as_mut_ptr(), 16);
            from_wide(&b)
        }
    }
}

fn colorref(argb: u32) -> COLORREF { (argb >> 16 & 0xFF) | (argb & 0xFF00) | (argb & 0xFF) << 16 }

/// Напис: рядок, центр по горизонталі й вертикалі, розмір, колір.
struct Label { text: String, x: f32, y: f32, size: f32, color: u32 }

unsafe fn paint(dc: HDC, b: &Board) {
    let (w, ht) = b.size;
    let mem = CreateCompatibleDC(dc);
    let bmp = CreateCompatibleBitmap(dc, w as i32, ht as i32);
    let old = SelectObject(mem, bmp);
    let mut g = std::ptr::null_mut();
    GdipCreateFromHDC(mem, &mut g);
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    GdipGraphicsClear(g, BACK);

    let (ux, uy) = (w / osk::WIDTH, ht / osk::HEIGHT);
    let gap = (uy * 0.035).max(1.5);
    let (shift, altgr, with_fn) = (b.osk.on(Mod::Shift), b.osk.on(Mod::AltGr), b.osk.on(Mod::Fn));
    let mut labels: Vec<Label> = vec![];
    for (i, c) in b.cells.iter().enumerate() {
        let (x, y, cw, ch) = (c.x * ux + gap, c.y * uy + gap, c.w * ux - gap * 2.0, c.h * uy - gap * 2.0);
        let header = matches!(c.what, What::App | What::Emoji | What::Dock | What::Close);
        let latch = match c.what {
            What::Mod(m) => b.osk.latch(m),
            What::Key(Code { scan: 0x3A, .. }, _) if b.caps => Latch::Locked,
            _ => Latch::Off,
        };
        let space = matches!(c.what, What::Key(Code { scan: 0x39, .. }, _));
        let fill = if b.osk.pressed(i) || latch == Latch::Locked { TOUCHED }
            else if latch == Latch::Once { ONCE }
            else if header { BACK }
            else if c.face == Face::Char || space { LETTER } else { SPECIAL };
        let ink = if fill == TOUCHED { ON_ACCENT } else { TEXT };
        round_rect(g, x, y, cw, ch, uy * 0.09, fill);

        let (mx, my) = (x + cw / 2.0, y + ch / 2.0);
        let (big, word) = (uy * 0.34, uy * 0.235);
        let mut put = |text: String, x: f32, y: f32, size: f32, color: u32| labels.push(Label { text, x, y, size, color });
        let fn_name = match c.what { What::Key(_, Some((_, n))) if with_fn => Some(n), _ => None };
        match (fn_name, c.face, c.what) {
            (Some(n), ..) => put(n.into(), mx, my, word, if fill == TOUCHED { ink } else { HINT }),
            (_, Face::Text(t), _) => put(t.into(), mx, my, word, ink),
            (_, Face::Lang, _) => put(language(b.layout), mx, my, word, ink),
            (_, Face::Icon(k), _) => icon(g, k, mx, my, uy * 0.13, ink, b.top),
            (_, Face::Char, What::Key(k, _)) => {
                let get = |s, c, a| symbol(k.scan, b.layout, s, c, a);
                let (base, upper, third) = (get(false, false, false), get(true, false, false), get(false, false, true));
                let letter = base.to_uppercase() == upper && base != upper;
                let quiet = if fill == TOUCHED { ink } else { MUTED };
                // Синім – усе, що змінилося через Shift або AltGr, як і з Fn.
                let changed = if fill == TOUCHED { ink } else { HINT };
                if altgr && !third.is_empty() {
                    put(get(shift, b.caps, true), mx, my, big, changed);
                } else if letter {
                    put(get(shift, b.caps, false), mx, my, big, ink);
                } else {
                    // Як на справжній клавіші: символ із Shift – зверху, менший.
                    let (main, other) = if shift { (upper, base) } else { (base, upper) };
                    put(main, mx, my + ch * 0.14, big * 0.9, if shift { changed } else { ink });
                    put(other, mx, my - ch * 0.26, big * 0.58, quiet);
                }
                if !altgr && third.chars().all(char::is_alphabetic) {
                    put(third, x + cw * 0.84, y + ch * 0.78, big * 0.6, if fill == TOUCHED { ink } else { HINT });
                }
            }
            _ => {}
        }
    }
    GdipFlush(g, FlushIntentionSync);
    GdipDeleteGraphics(g);

    SetBkMode(mem, TRANSPARENT as _);
    labels.sort_by(|a, b| a.size.total_cmp(&b.size));
    for group in labels.chunk_by(|a, b| a.size == b.size) {
        let font = CreateFontW(-(group[0].size as i32), 0, 0, 0, 600, 0, 0, 0, DEFAULT_CHARSET as _, 0, 0,
            ANTIALIASED_QUALITY as _, 0, wide("Segoe UI").as_ptr());
        let prev = SelectObject(mem, font);
        for t in group.iter().filter(|t| !t.text.is_empty()) {
            SetTextColor(mem, colorref(t.color));
            let (x, y) = (t.x as i32, t.y as i32);
            let mut r = RECT { left: x - 200, top: y - 100, right: x + 200, bottom: y + 100 };
            DrawTextW(mem, wide(&t.text).as_ptr(), -1, &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
        }
        SelectObject(mem, prev);
        DeleteObject(font);
    }

    BitBlt(dc, 0, 0, w as i32, ht as i32, mem, 0, 0, SRCCOPY);
    SelectObject(mem, old);
    DeleteObject(bmp);
    DeleteDC(mem);
}

unsafe fn round_rect(g: *mut GpGraphics, x: f32, y: f32, w: f32, h: f32, r: f32, color: u32) {
    let (mut path, mut brush) = (std::ptr::null_mut(), std::ptr::null_mut());
    GdipCreatePath(FillModeAlternate, &mut path);
    GdipCreateSolidFill(color, &mut brush);
    let d = r * 2.0;
    for (cx, cy, a) in [(x, y, 180.0), (x + w - d, y, 270.0), (x + w - d, y + h - d, 0.0), (x, y + h - d, 90.0)] {
        GdipAddPathArc(path, cx, cy, d, d, a, 90.0);
    }
    GdipClosePathFigure(path);
    GdipFillPath(g, brush as _, path);
    GdipDeleteBrush(brush as _);
    GdipDeletePath(path);
}

/// Значок навколо центра (x, y); `s` – половина його висоти.
unsafe fn icon(g: *mut GpGraphics, k: Icon, x: f32, y: f32, s: f32, color: u32, docked_top: bool) {
    let mut pen = std::ptr::null_mut();
    GdipCreatePen1(color, (s * 0.24).max(1.5), UnitPixel, &mut pen);
    GdipSetPenLineCap197819(pen, LineCapRound, LineCapRound, DashCapFlat);
    GdipSetPenLineJoin(pen, LineJoinRound);
    let line = |pts: &[(f32, f32)]| {
        let p: Vec<_> = pts.iter().map(|(a, b)| PointF { X: x + a * s, Y: y + b * s }).collect();
        GdipDrawLines(g, pen, p.as_ptr(), p.len() as i32);
    };
    let cross = |cx: f32, r: f32| {
        line(&[(cx - r, -r), (cx + r, r)]);
        line(&[(cx - r, r), (cx + r, -r)]);
    };
    match k {
        Icon::Left => line(&[(0.35, -0.7), (-0.35, 0.0), (0.35, 0.7)]),
        Icon::Right => line(&[(-0.35, -0.7), (0.35, 0.0), (-0.35, 0.7)]),
        Icon::Up => line(&[(-0.7, 0.35), (0.0, -0.35), (0.7, 0.35)]),
        Icon::Down => line(&[(-0.7, -0.35), (0.0, 0.35), (0.7, -0.35)]),
        Icon::Close => cross(0.0, 0.8),
        Icon::Back => {
            line(&[(-1.5, 0.0), (-0.7, -0.9), (1.3, -0.9), (1.3, 0.9), (-0.7, 0.9), (-1.5, 0.0), (-0.7, -0.9)]);
            cross(0.35, 0.38);
        }
        // Прямокутник – екран, стрілка показує, куди переїде клавіатура.
        Icon::Dock => {
            let d = if docked_top { 1.0 } else { -1.0 };
            line(&[(-1.0, -d), (1.0, -d)].map(|(a, b)| (a, -b)));
            line(&[(0.0, -0.9 * d), (0.0, 0.55 * d)]);
            line(&[(-0.55, 0.0), (0.0, 0.55 * d), (0.55, 0.0)]);
        }
        Icon::Win => for (a, b) in [(-0.95, -0.95), (0.08, -0.95), (-0.95, 0.08), (0.08, 0.08)] {
            round_rect(g, x + a * s, y + b * s, s * 0.87, s * 0.87, s * 0.08, color);
        },
        Icon::Emoji => {
            GdipDrawEllipse(g, pen, x - s, y - s, s * 2.0, s * 2.0);
            GdipDrawArc(g, pen, x - s * 0.5, y - s * 0.45, s, s, 20.0, 140.0);
            for a in [-0.38, 0.38] { line(&[(a, -0.32), (a, -0.25)]); }
        }
    }
    GdipDeletePen(pen);
}
