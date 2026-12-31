use super::{Diag, Drivers};
use crate::engine::{Input, Output};

#[derive(Default)]
pub struct Backend;

impl Backend {
    pub fn new() -> Self { Backend }
    /// GOPAD_DEMO="маска,lx,ly" імітує натиснуті кнопки.
    pub fn poll(&mut self) -> (Input, bool) {
        let Ok(s) = std::env::var("GOPAD_DEMO") else { return (Input::default(), false) };
        let v: Vec<f32> = s.split(',').filter_map(|x| x.parse().ok()).collect();
        let at = |i: usize| v.get(i).copied().unwrap_or(0.0);
        (Input { buttons: at(0) as u32, lx: at(1), ly: at(2), ..Default::default() }, true)
    }
    pub fn apply(&mut self, _: &Output) {}
    pub fn set_virtual(&mut self, on: bool) -> Result<(), String> {
        if on { Err("Доступно лише у Windows".into()) } else { Ok(()) }
    }
    pub fn diag(&self) -> Diag { Diag::default() }
}

pub fn foreground_exe() -> Option<String> { None }
pub fn running_apps() -> Vec<String> { vec!["cyberpunk2077.exe".into(), "steam.exe".into()] }
pub fn run(_: &str, _: &str) -> Result<(), String> { Ok(()) }
pub fn drivers() -> Drivers { Drivers::default() }
pub fn autostart() -> bool { false }
pub fn set_autostart(_: bool) -> Result<(), String> { Ok(()) }
pub fn is_admin() -> bool { false }
pub fn restart_as_admin() {}
pub fn on_screen_keyboard() {}
pub fn pick_file() -> Option<String> { None }
pub fn already_running() -> bool { false }
pub fn start_tray() {}
pub fn show_window() {}
pub fn hide_window() {}
pub fn restore_pad() {}
