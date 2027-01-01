use super::{Diag, Drivers, Foreground};
use crate::engine::{Input, Output};

#[derive(Default)]
pub struct Backend;

impl Backend {
    pub fn new() -> Self { Backend }
    pub fn vibration(&mut self, _: u8) {}
    /// GOPAD_DEMO="маска,lx,ly" імітує натиснуті кнопки.
    pub fn poll(&mut self) -> (Input, bool) {
        let Ok(s) = std::env::var("GOPAD_DEMO") else { return (Input::default(), false) };
        let v: Vec<f32> = s.split(',').filter_map(|x| x.parse().ok()).collect();
        let at = |i: usize| v.get(i).copied().unwrap_or(0.0);
        (Input { buttons: at(0) as u32, lx: at(1), ly: at(2), ..Default::default() }, true)
    }
    pub fn apply(&mut self, _: &Output) {}
    pub fn set_virtual(&mut self, hide: Option<bool>) -> Result<(), String> {
        if hide.is_some() { Err("Доступно лише у Windows".into()) } else { Ok(()) }
    }
    pub fn pad_alive(&self) -> bool { true }
    pub fn is_hidden(&self) -> bool { false }
    pub fn diag(&self) -> Diag { Diag::default() }
}

pub fn foreground_exe() -> Foreground { Foreground::Unknown }
pub fn shell_reads_dpad() -> bool { false }
pub fn is_running(_: &str) -> bool { true }
pub fn notify(_: &str) {}
pub fn stay_fast() {}
pub fn running_apps() -> Vec<String> { vec!["cyberpunk2077.exe".into(), "steam.exe".into()] }
pub fn run(_: &str, _: &str) -> Result<(), String> { Ok(()) }
pub fn drivers() -> Drivers { Drivers::default() }
pub fn autostart() -> bool { false }
pub fn set_autostart(_: bool) -> Result<(), String> { Ok(()) }
pub fn refresh_autostart() {}
pub fn is_admin() -> bool { false }
pub fn restart_as_admin() {}
pub fn toggle_keyboard() {}
pub fn toggle_panel() {}
pub fn enable_gyro() {}
pub fn start_hardware(_: crate::panel::Power, _: Option<bool>) {}
pub fn start_typing(_: bool) {}
pub fn quiet_windows_keyboard(_: bool) {}
pub fn last_touch() -> String { String::new() }
pub fn show_keyboard() {}
pub fn pick_file() -> Option<String> { None }
pub fn already_running() -> bool { false }
pub fn start_tray() {}
pub fn show_window() {}
pub fn toggle_window() {}
pub fn hide_window() {}
pub fn restore_pad() {}
pub fn legion_space_running() -> bool { std::env::var_os("GOPAD_LEGION").is_some() }
pub fn close_legion_space() {}
pub fn legion_service_start() -> Option<u32> { None }
pub fn set_legion_space(_: bool, _: Option<u32>) -> Result<(), String> { Ok(()) }
pub fn elevated_task() -> bool { false }
