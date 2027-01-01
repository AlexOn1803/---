#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]

mod engine;
mod keys;
mod links;
mod model;
mod osk;
mod panel;
mod platform;
mod raw;
mod runtime;
mod ui;

use eframe::egui;

pub const TITLE: &str = "GoPad";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

fn main() -> eframe::Result {
    if platform::elevated_task() { return Ok(()); }
    if platform::already_running() { return Ok(()); }
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        platform::restore_pad(); // щоб збій не лишив приставку без геймпада
        default_hook(info);
    }));
    platform::start_tray();
    platform::refresh_autostart();
    let shared = runtime::start(model::Config::load());
    let (power, limit) = { let c = shared.config.lock().unwrap(); (c.power.clone(), c.charge_limit) };
    platform::start_hardware(power, limit);
    let auto = shared.config.lock().unwrap().auto_keyboard;
    platform::start_typing(auto);
    let hidden = std::env::args().any(|a| a == "--hidden");
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title(TITLE)
            .with_inner_size([1100.0, 680.0]).with_min_inner_size([720.0, 420.0])
            .with_icon(eframe::icon_data::from_png_bytes(include_bytes!("../res/icon.png")).unwrap()),
        ..Default::default()
    };
    eframe::run_native(TITLE, options, Box::new(move |cc| Ok(Box::new(ui::App::new(cc, shared, hidden)))))
}
