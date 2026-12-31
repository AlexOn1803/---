//! Фоновий потік: геймпад → рушій → система, а також вибір пресета під гру.

use crate::engine::{Engine, Event, Input, Output};
use crate::model::Config;
use crate::platform::{self, Backend, Diag};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

const TICK: Duration = Duration::from_millis(4);

/// Стан, який показує екран.
#[derive(Clone, Default)]
pub struct Live {
    pub input: Input,
    pub connected: bool,
    pub virtual_on: bool,
    pub error: Option<String>,
    pub game: Option<String>,
    pub diag: Diag,
}

pub struct Shared {
    pub config: Mutex<Config>,
    pub live: Mutex<Live>,
    /// Екран чекає на кнопки для комбінації – дії тимчасово не виконуються.
    pub capture: AtomicBool,
    stop: AtomicBool,
    stopped: AtomicBool,
}

static SHARED: OnceLock<Arc<Shared>> = OnceLock::new();

pub fn start(config: Config) -> Arc<Shared> {
    let shared = Arc::new(Shared {
        config: Mutex::new(config), live: Default::default(), capture: AtomicBool::new(false),
        stop: AtomicBool::new(false), stopped: AtomicBool::new(false),
    });
    let _ = SHARED.set(shared.clone());
    let s = shared.clone();
    std::thread::spawn(move || work(s));
    shared
}

/// Відпускає всі клавіші й зупиняє потік перед виходом.
pub fn shutdown() {
    let Some(s) = SHARED.get() else { return };
    s.stop.store(true, Ordering::SeqCst);
    for _ in 0..200 {
        if s.stopped.load(Ordering::SeqCst) { break; }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Пресет для гри, якщо він є.
pub fn preset_for(c: &Config, exe: &str) -> Option<usize> {
    c.presets.iter().position(|p| p.games.iter().any(|g| g.eq_ignore_ascii_case(exe)))
}

/// Памʼятає, який пресет людина вибрала сама, щоб повернути його після гри.
#[derive(Default)]
pub struct AutoSwitch {
    game: Option<String>,
    back: Option<String>,
}

impl AutoSwitch {
    /// Викликається, коли на передньому плані інша програма. Повертає новий активний пресет.
    pub fn focus(&mut self, c: &Config, exe: &str) -> Option<usize> {
        if exe == "gopad.exe" || self.game.as_deref() == Some(exe) { return None; }
        self.game = Some(exe.into());
        if !c.auto_switch { self.back = None; return None; }
        match preset_for(c, exe) {
            Some(i) => {
                self.back.get_or_insert_with(|| c.presets[c.active].name.clone());
                (i != c.active).then_some(i)
            }
            None => {
                let back = self.back.take()?;
                c.presets.iter().position(|p| p.name == back).filter(|i| *i != c.active)
            }
        }
    }
}

fn work(s: Arc<Shared>) {
    let mut backend = Backend::new();
    let mut engine = Engine::default();
    let mut auto = AutoSwitch::default();
    let start = Instant::now();
    let mut last = start;
    let mut slow = start - Duration::from_secs(1);
    let mut virtual_wanted = false;
    let mut error = None;
    let mut current = String::new();

    while !s.stop.load(Ordering::SeqCst) {
        std::thread::sleep(TICK);
        let now = Instant::now();
        let dt = (now - last).as_secs_f32().min(0.05);
        last = now;

        let (enabled, preset, want) = {
            let c = s.config.lock().unwrap();
            (c.enabled, c.presets[c.active].clone(), c.virtual_pad && c.enabled)
        };
        if want != virtual_wanted {
            virtual_wanted = want;
            error = backend.set_virtual(want).err();
            if error.is_some() { s.config.lock().unwrap().virtual_pad = false; }
        }
        if preset.name != current {
            current = preset.name.clone();
            engine.reset();
        }

        let (input, connected) = backend.poll();
        let mut out = engine.step(start.elapsed().as_secs_f64() * 1000.0, dt, &input, &preset);
        if !enabled || s.capture.load(Ordering::SeqCst) {
            // Геймпад при цьому лишається звичайним геймпадом.
            out = Output { pad: input, ..Default::default() };
        }
        backend.apply(&out);
        for e in out.events.drain(..) { handle(&s, e, &mut error); }

        let refresh = now - slow > Duration::from_millis(400);
        if refresh {
            slow = now;
            if let Some(exe) = platform::foreground_exe() {
                let mut c = s.config.lock().unwrap();
                if let Some(i) = auto.focus(&c, &exe) { c.active = i; }
            }
        }
        let mut live = s.live.lock().unwrap();
        live.input = input;
        live.connected = connected;
        live.virtual_on = virtual_wanted && error.is_none();
        live.error.clone_from(&error);
        live.game.clone_from(&auto.game);
        if refresh { live.diag = backend.diag(); }
    }
    backend.apply(&Output::default());
    let _ = backend.set_virtual(false);
    s.stopped.store(true, Ordering::SeqCst);
}

fn handle(s: &Shared, e: Event, error: &mut Option<String>) {
    match e {
        Event::Run { path, args } => *error = platform::run(&path, &args).err(),
        Event::ShowApp => platform::show_window(),
        Event::NextPreset => {
            let mut c = s.config.lock().unwrap();
            c.active = (c.active + 1) % c.presets.len();
        }
        Event::Preset(name) => {
            let mut c = s.config.lock().unwrap();
            if let Some(i) = c.presets.iter().position(|p| p.name == name) { c.active = i; }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn game_switches_preset_and_back() {
        let mut c = Config::default();
        c.active = 1;
        c.presets[2].games = vec!["game.exe".into()];
        let mut a = AutoSwitch::default();
        assert_eq!(a.focus(&c, "steam.exe"), None);
        assert_eq!(a.focus(&c, "game.exe"), Some(2));
        c.active = 2;
        assert_eq!(a.focus(&c, "gopad.exe"), None);
        c.active = 0; // людина вибрала інший пресет прямо в грі
        assert_eq!(a.focus(&c, "game.exe"), None);
        assert_eq!(a.focus(&c, "explorer.exe"), Some(1));
    }

    #[test]
    fn auto_switch_can_be_disabled() {
        let mut c = Config { auto_switch: false, ..Default::default() };
        c.presets[2].games = vec!["game.exe".into()];
        assert_eq!(AutoSwitch::default().focus(&c, "game.exe"), None);
    }
}
