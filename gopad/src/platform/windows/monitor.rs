//! Рядок із кадрами й навантаженням поверх гри. Дотиків не перехоплює.
use super::draw::{self, Align, Canvas, Font, ACCENT, MUTED, TEXT};
use super::{frames, hardware, *};
use crate::panel::{self, HEIGHT};

const CLASS: &str = "GoPadMonitor";
const ROW: f32 = 22.0;

fn window() -> HWND { unsafe { FindWindowW(wide(CLASS).as_ptr(), std::ptr::null()) } }

fn level() -> u8 { crate::runtime::shared().map_or(0, |s| s.config.lock().unwrap().monitor) }

pub unsafe fn create(inst: HINSTANCE) {
    draw::overlay(inst, CLASS, Some(proc), 205);
    let h = window();
    SetWindowLongPtrW(h, GWL_EXSTYLE, GetWindowLongPtrW(h, GWL_EXSTYLE) | WS_EX_TRANSPARENT as isize);
    apply();
}

/// Вмикає або вимикає рядок відповідно до налаштувань.
pub unsafe fn apply() {
    let (h, on) = (window(), level() > 0);
    hardware::watch(on);
    std::thread::spawn(move || if on { frames::start() } else { frames::stop() });
    if on {
        place(h);
        SetTimer(h, 1, 500, None);
    } else {
        KillTimer(h, 1);
        ShowWindow(h, SW_HIDE);
    }
}

fn rows() -> Vec<(&'static str, String)> { panel::monitor(level(), &hardware::snapshot(), frames::read()) }

unsafe fn place(h: HWND) {
    let r = draw::game_monitor();
    let s = (r.right - r.left).min(r.bottom - r.top) as f32 / HEIGHT;
    let n = rows().len() as f32;
    let (w, ht) = ((128.0 * s) as i32, ((n * ROW + 10.0) * s) as i32);
    let at = (r.left + (8.0 * s) as i32, r.top + (8.0 * s) as i32);
    let mut now: RECT = std::mem::zeroed();
    GetWindowRect(h, &mut now);
    // Гра могла стати повноекранною поверх нас, тож щоразу повертаємося нагору.
    SetWindowPos(h, HWND_TOPMOST, at.0, at.1, w, ht, SWP_NOACTIVATE | SWP_SHOWWINDOW);
    if (now.right - now.left, now.bottom - now.top) != (w, ht) {
        SetWindowRgn(h, CreateRoundRectRgn(0, 0, w + 1, ht + 1, (14.0 * s) as i32, (14.0 * s) as i32), 1);
    }
    InvalidateRect(h, std::ptr::null(), 0);
}

unsafe extern "system" fn proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER => place(h),
        WM_NCHITTEST => return HTTRANSPARENT as LRESULT,
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(h, &mut ps);
            let mut r: RECT = std::mem::zeroed();
            GetClientRect(h, &mut r);
            let mut cv = Canvas::new(dc, r.right as f32, r.bottom as f32);
            let s = r.right as f32 / 128.0;
            for (i, (name, value)) in rows().iter().enumerate() {
                let rect = [9.0 * s, (5.0 + i as f32 * ROW) * s, 110.0 * s, ROW * s];
                cv.text(name, rect, Align::Left, Font::Plain, 13.0 * s, MUTED);
                cv.text(value, rect, Align::Right, Font::Bold, 15.0 * s, if i == 0 { ACCENT } else { TEXT });
            }
            cv.finish(dc);
            EndPaint(h, &ps);
        }
        _ => return DefWindowProcW(h, msg, w, l),
    }
    0
}
