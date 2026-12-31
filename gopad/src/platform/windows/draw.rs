//! Малювання вікон поверх гри: згладжені фігури GDI+ і текст GDI в одному буфері.
use super::*;
use windows_sys::Win32::Graphics::GdiPlus::*;

pub const BACK: u32 = 0xFF14_1820;
pub const CARD: u32 = 0xFF22_2A34;
pub const TEXT: u32 = 0xFFF2_F5F8;
pub const MUTED: u32 = 0xFFA4_B0BC;
pub const ACCENT: u32 = 0xFFFF_9D4D;
pub const ON_ACCENT: u32 = 0xFF20_1408;

pub unsafe fn init() {
    let mut token = 0;
    let input = GdiplusStartupInput { GdiplusVersion: 1, DebugEventCallback: 0, SuppressBackgroundThread: 0, SuppressExternalCodecs: 0 };
    GdiplusStartup(&mut token, &input, std::ptr::null_mut());
}

#[derive(Clone, Copy, PartialEq)]
pub enum Align { Left, Center, Right }

/// Шрифт: звичайний, напівжирний, значки Windows.
#[derive(Clone, Copy, PartialEq)]
pub enum Font { Plain, Bold, Icon }

struct Label { text: String, rect: [f32; 4], align: Align, font: Font, size: f32, color: u32, wrap: bool }

pub struct Canvas { mem: HDC, bmp: HBITMAP, old: HGDIOBJ, g: *mut GpGraphics, labels: Vec<Label>, size: (i32, i32) }

fn colorref(argb: u32) -> COLORREF { (argb >> 16 & 0xFF) | (argb & 0xFF00) | (argb & 0xFF) << 16 }

impl Canvas {
    pub unsafe fn new(dc: HDC, w: f32, h: f32) -> Canvas {
        let mem = CreateCompatibleDC(dc);
        let bmp = CreateCompatibleBitmap(dc, w as i32, h as i32);
        let old = SelectObject(mem, bmp);
        SetBkMode(mem, TRANSPARENT as _);
        let mut g = std::ptr::null_mut();
        GdipCreateFromHDC(mem, &mut g);
        GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        GdipGraphicsClear(g, BACK);
        Canvas { mem, bmp, old, g, labels: vec![], size: (w as i32, h as i32) }
    }

    pub unsafe fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, color: u32) {
        let (mut path, mut brush) = (std::ptr::null_mut(), std::ptr::null_mut());
        GdipCreatePath(FillModeAlternate, &mut path);
        GdipCreateSolidFill(color, &mut brush);
        let d = (r * 2.0).min(w).min(h).max(0.1);
        for (cx, cy, a) in [(x, y, 180.0), (x + w - d, y, 270.0), (x + w - d, y + h - d, 0.0), (x, y + h - d, 90.0)] {
            GdipAddPathArc(path, cx, cy, d, d, a, 90.0);
        }
        GdipClosePathFigure(path);
        GdipFillPath(self.g, brush as _, path);
        GdipDeleteBrush(brush as _);
        GdipDeletePath(path);
    }

    pub unsafe fn circle(&mut self, x: f32, y: f32, r: f32, color: u32) { self.rect(x - r, y - r, r * 2.0, r * 2.0, r, color); }

    unsafe fn pen(&self, width: f32, color: u32, draw: impl FnOnce(*mut GpPen)) {
        let mut pen = std::ptr::null_mut();
        GdipCreatePen1(color, width, UnitPixel, &mut pen);
        GdipSetPenLineCap197819(pen, LineCapRound, LineCapRound, DashCapFlat);
        GdipSetPenLineJoin(pen, LineJoinRound);
        draw(pen);
        GdipDeletePen(pen);
    }

    pub unsafe fn line(&mut self, pts: &[(f32, f32)], width: f32, color: u32) {
        let p: Vec<_> = pts.iter().map(|(x, y)| PointF { X: *x, Y: *y }).collect();
        self.pen(width, color, |pen| { GdipDrawLines(self.g, pen, p.as_ptr(), p.len() as i32); });
    }

    /// Дуга кола; кути в градусах, 0 – праворуч, далі за годинниковою стрілкою.
    pub unsafe fn arc(&mut self, x: f32, y: f32, r: f32, from: f32, sweep: f32, width: f32, color: u32) {
        self.pen(width, color, |pen| { GdipDrawArc(self.g, pen, x - r, y - r, r * 2.0, r * 2.0, from, sweep); });
    }

    pub fn text(&mut self, text: &str, rect: [f32; 4], align: Align, font: Font, size: f32, color: u32) {
        if !text.is_empty() { self.labels.push(Label { text: text.into(), rect, align, font, size, color, wrap: false }); }
    }

    pub fn paragraph(&mut self, text: &str, rect: [f32; 4], size: f32, color: u32) {
        self.labels.push(Label { text: text.into(), rect, align: Align::Left, font: Font::Plain, size, color, wrap: true });
    }

    /// Виводить накопичений текст. Після цього можна малювати поверх нього.
    pub unsafe fn flush(&mut self) {
        GdipFlush(self.g, FlushIntentionSync);
        self.labels.sort_by(|a, b| (a.font as u8).cmp(&(b.font as u8)).then(a.size.total_cmp(&b.size)));
        for group in self.labels.chunk_by(|a, b| a.size == b.size && a.font == b.font) {
            let (face, weight) = match group[0].font {
                Font::Plain => ("Segoe UI", 400),
                Font::Bold => ("Segoe UI", 600),
                Font::Icon => ("Segoe Fluent Icons", 400),
            };
            let font = CreateFontW(-(group[0].size as i32), 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET as _, 0, 0,
                ANTIALIASED_QUALITY as _, 0, wide(face).as_ptr());
            let prev = SelectObject(self.mem, font);
            for t in group {
                SetTextColor(self.mem, colorref(t.color));
                let [x, y, w, h] = t.rect;
                let mut r = RECT { left: x as i32, top: y as i32, right: (x + w) as i32, bottom: (y + h) as i32 };
                let align = match t.align { Align::Left => DT_LEFT, Align::Center => DT_CENTER, Align::Right => DT_RIGHT };
                let how = if t.wrap { DT_WORDBREAK } else { DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS };
                DrawTextW(self.mem, wide(&t.text).as_ptr(), -1, &mut r, align | how | DT_NOPREFIX);
            }
            SelectObject(self.mem, prev);
            DeleteObject(font);
        }
        self.labels.clear();
        GdiFlush();
    }

    pub unsafe fn finish(mut self, dc: HDC) {
        self.flush();
        GdipDeleteGraphics(self.g);
        BitBlt(dc, 0, 0, self.size.0, self.size.1, self.mem, 0, 0, SRCCOPY);
        SelectObject(self.mem, self.old);
        DeleteObject(self.bmp);
        DeleteDC(self.mem);
    }
}

/// Вікно поверх усього, яке не забирає фокус у гри.
pub unsafe fn overlay(inst: HINSTANCE, class: &str, proc: WNDPROC, alpha: u8) {
    let class = wide(class);
    let mut wc: WNDCLASSW = std::mem::zeroed();
    wc.lpfnWndProc = proc;
    wc.hInstance = inst;
    wc.hCursor = LoadCursorW(std::ptr::null_mut(), IDC_ARROW);
    wc.lpszClassName = class.as_ptr();
    RegisterClassW(&wc);
    let h = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, class.as_ptr(),
        std::ptr::null(), WS_POPUP, 0, 0, 1, 1, std::ptr::null_mut(), std::ptr::null_mut(), inst, std::ptr::null());
    SetLayeredWindowAttributes(h, 0, alpha, LWA_ALPHA);
}

/// Екран, на якому зараз гра.
pub unsafe fn game_monitor() -> RECT {
    let mut mi: MONITORINFO = std::mem::zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTOPRIMARY), &mut mi);
    mi.rcMonitor
}

/// Точка дотику з повідомлення WM_POINTER* у координатах вікна.
pub unsafe fn touch_point(h: HWND, l: LPARAM) -> (i32, i32) {
    let mut p = POINT { x: l as i16 as i32, y: (l >> 16) as i16 as i32 };
    ScreenToClient(h, &mut p);
    (p.x, p.y)
}
