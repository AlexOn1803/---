//! Фоновий потік: геймпад → рушій → система, а також вибір пресета під гру.

use crate::engine::{Engine, Event, Input, Output};
use crate::model::Config;
use crate::platform::{self, Backend, Diag};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

const TICK: Duration = Duration::from_millis(4);
/// Скільки чекати на геймпад після повної заміни; довше, ніж він прокидається зі сну.
const PAD_LOST: Duration = Duration::from_secs(8);
const LEGION_CHECK: Duration = Duration::from_millis(1500);

/// Стан, який показує екран.
#[derive(Clone, Default)]
pub struct Live {
    pub input: Input,
    pub connected: bool,
    pub virtual_on: bool,
    pub error: Option<String>,
    pub game: Option<String>,
    pub save_error: Option<String>,
    pub legion_space: bool,
    pub diag: Diag,
}

pub struct Shared {
    pub config: Mutex<Config>,
    pub live: Mutex<Live>,
    /// Екран чекає на кнопки для комбінації – дії тимчасово не виконуються.
    pub capture: AtomicBool,
    /// Натиснути кнопку Xbox на віртуальному геймпаді.
    pub guide: AtomicBool,
    stop: AtomicBool,
    stopped: AtomicBool,
}

static SHARED: OnceLock<Arc<Shared>> = OnceLock::new();

pub fn start(config: Config) -> Arc<Shared> {
    let shared = Arc::new(Shared {
        config: Mutex::new(config), live: Default::default(), capture: AtomicBool::new(false),
        guide: AtomicBool::new(false),
        stop: AtomicBool::new(false), stopped: AtomicBool::new(false),
    });
    let _ = SHARED.set(shared.clone());
    let s = shared.clone();
    std::thread::spawn(move || work(s));
    shared
}

pub fn shared() -> Option<&'static Arc<Shared>> { SHARED.get() }

/// Вимикає або вмикає Legion Space. Windows просить дозвіл адміністратора: у нього є своя служба.
pub fn block_legion_space(block: bool) -> Result<(), String> {
    let Some(s) = SHARED.get() else { return Ok(()) };
    let mut start = s.config.lock().unwrap().legion_service_start;
    // Уже вимкнену службу не запамʼятовуємо, інакше її не вдалося б повернути.
    if block { start = platform::legion_service_start().filter(|s| *s != 4).or(start); }
    platform::set_legion_space(!block, start)?;
    let mut c = s.config.lock().unwrap();
    c.block_legion_space = block;
    c.legion_service_start = start;
    Ok(())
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

/// Вікна системи, що зʼявляються поверх гри на мить: через них пресет не змінюємо.
const TRANSIENT: [&str; 6] = ["textinputhost.exe", "shellexperiencehost.exe", "startmenuexperiencehost.exe",
    "searchhost.exe", "gamebar.exe", "lockapp.exe"];

/// Вибирає пресет під гру. Вибір людини завжди важливіший за автоматику.
#[derive(Default)]
pub struct AutoSwitch {
    /// Що вибрано поза іграми; це ж зберігається у файл.
    base: String,
    /// Пресети, вибрані вручну просто в грі: діють для неї до виходу з GoPad.
    pins: HashMap<String, String>,
    program: Option<String>,
    candidate: Option<String>,
    in_game: bool,
}

impl AutoSwitch {
    pub fn new(c: &Config) -> Self {
        AutoSwitch { base: c.presets[c.active].name.clone(), ..Default::default() }
    }

    /// Повідомляє програму на передньому плані; повертає пресет, на який слід перейти.
    pub fn focus(&mut self, c: &Config, exe: &str) -> Option<usize> {
        if TRANSIENT.contains(&exe) { return None; }
        // Alt+Tab на мить показує інші вікна, тож зважаємо лише на те, що втрималося.
        let steady = self.candidate.as_deref() == Some(exe);
        self.candidate = Some(exe.into());
        if !steady || self.program.as_deref() == Some(exe) { return None; }
        self.program = Some(exe.into());
        let index = |n: &str| c.presets.iter().position(|p| p.name == n);
        let target = match preset_for(c, exe).filter(|_| c.auto_switch) {
            Some(i) => {
                self.in_game = true;
                self.pins.get(exe).and_then(|n| index(n)).or(Some(i))
            }
            None if std::mem::take(&mut self.in_game) && c.auto_switch => index(&self.base),
            None => { self.base.clone_from(&c.presets[c.active].name); None }
        };
        target.filter(|i| *i != c.active)
    }

    fn game(&self) -> Option<&str> { self.program.as_deref().filter(|_| self.in_game) }

    /// Гру закрито, хоч на екрані досі GoPad: далі вибір стосується вже не її.
    pub fn leave(&mut self, c: &Config) -> Option<usize> {
        self.in_game = false;
        self.program = None;
        self.candidate = None;
        c.presets.iter().position(|p| p.name == self.base).filter(|i| *i != c.active && c.auto_switch)
    }

    /// Людина сама вибрала пресет: на екрані або кнопкою.
    pub fn manual(&mut self, name: &str) {
        match &self.program {
            Some(p) if self.in_game => { self.pins.insert(p.clone(), name.into()); }
            _ => self.base = name.into(),
        }
    }

    pub fn renamed(&mut self, old: &str, new: &str) {
        for n in self.pins.values_mut().chain([&mut self.base]) { if n == old { *n = new.into(); } }
    }

    /// Налаштування для файлу: з пресетом людини, а не тимчасовим ігровим.
    pub fn to_save(&self, c: &Config) -> Config {
        let mut c = c.clone();
        if let Some(i) = c.presets.iter().position(|p| p.name == self.base) { c.active = i; }
        c
    }
}

fn own_power(c: &Config) -> Option<String> {
    let p = &c.presets[c.active];
    p.power.as_ref().map(|_| p.name.clone())
}

fn work(s: Arc<Shared>) {
    platform::stay_fast();
    let mut guide_until = Instant::now();
    let mut backend = Backend::new();
    let mut engine = Engine::default();
    let first = s.config.lock().unwrap().clone();
    let mut auto = AutoSwitch::new(&first);
    let mut active = (first.active, first.presets[first.active].name.clone());
    let mut saved = first.clone();
    let mut pending = first.clone();
    let mut own_window = false;
    let mut save_error = None;
    let start = Instant::now();
    let mut last = start;
    let mut slow = start - Duration::from_secs(1);
    let mut legion_at = slow;
    let mut legion_space = false;
    let mut virtual_wanted = None;
    let mut alive = start;
    let mut error = None;
    let mut gyro_ready = false;
    // Чия потужність діє: назва пресета з власною або нічого, коли загальна.
    let mut power_of = own_power(&first);

    while !s.stop.load(Ordering::SeqCst) {
        std::thread::sleep(TICK);
        let now = Instant::now();
        let dt = (now - last).as_secs_f32().min(0.05);
        last = now;

        let (enabled, mut preset, want, arrows_once) = {
            let c = s.config.lock().unwrap();
            backend.vibration(c.vibration);
            let name = &c.presets[c.active].name;
            if *name != active.1 {
                // Та сама позиція, а старої назви вже немає – пресет просто перейменували.
                if c.active == active.0 && !c.presets.iter().any(|p| p.name == active.1) && c.presets.len() == pending.presets.len() {
                    auto.renamed(&active.1, name);
                } else {
                    auto.manual(name);
                    engine.reset();
                    platform::notify(name);
                }
                active.1.clone_from(name);
            }
            active.0 = c.active;
            // Перемикання між пресетами без власної потужності нічого не змінює.
            let owner = own_power(&c);
            if owner != power_of {
                platform::set_power(c.power_now().clone());
                power_of = owner;
            }
            (c.enabled, c.current(), (c.virtual_pad && c.enabled).then_some(c.hide_pad), c.arrows_once)
        };
        if want != virtual_wanted {
            virtual_wanted = want;
            alive = now;
            let result = backend.set_virtual(None).and_then(|_| backend.set_virtual(want));
            // Після збою перемикач вимикається сам; причина при цьому має лишитися на екрані.
            if want.is_some() { error = result.err(); }
            if want.is_some() && error.is_some() { s.config.lock().unwrap().virtual_pad = false; }
        }

        let (input, connected) = backend.poll();
        // Краще два геймпади, ніж жодного: якщо із заміною немає живого сигналу, повертаємо як було.
        if virtual_wanted.is_none() || (connected && backend.pad_alive()) { alive = now; }
        if now - alive > PAD_LOST {
            let _ = backend.set_virtual(None);
            virtual_wanted = None;
            s.config.lock().unwrap().virtual_pad = false;
            error = Some("Повну заміну вимкнено: геймпад перестав відповідати. Справжній геймпад повернуто".into());
        }
        // Сховану хрестовину Windows не бачить, тож там стрілки потрібні.
        if arrows_once && !backend.is_hidden() && platform::shell_reads_dpad() { preset.without_arrows(); }
        let gyro = connected && enabled && preset.gyro.mode != crate::model::GyroMode::Off;
        if gyro && !gyro_ready { platform::enable_gyro(); }
        gyro_ready = gyro;
        let mut out = engine.step(start.elapsed().as_secs_f64() * 1000.0, dt, &input, &preset);
        if !enabled || (own_window && s.capture.load(Ordering::SeqCst)) {
            // Геймпад при цьому лишається звичайним геймпадом.
            out = Output { pad: input, ..Default::default() };
        }
        if s.guide.swap(false, Ordering::SeqCst) { guide_until = now + Duration::from_millis(120); }
        if now < guide_until { out.pad.buttons |= crate::model::Btn::Guide.bit(); }
        backend.apply(&out);
        for e in out.events.drain(..) { handle(&s, e, &mut error); }

        let refresh = now - slow > Duration::from_millis(400);
        if refresh {
            slow = now;
            let front = platform::foreground_exe();
            own_window = front == platform::Foreground::Own;
            let mut c = s.config.lock().unwrap();
            let next = match front {
                platform::Foreground::Other(exe) => auto.focus(&c, &exe),
                _ if auto.game().is_some_and(|g| !platform::is_running(g)) => auto.leave(&c),
                _ => None,
            };
            if let Some(i) = next {
                c.active = i;
                active = (i, c.presets[i].name.clone());
                engine.reset();
                platform::notify(&active.1);
            }
            // Зберігаємо, щойно зміни припинилися: інакше писали б файл на кожну літеру назви.
            let now = auto.to_save(&c);
            drop(c);
            if now != saved && now == pending {
                save_error = now.save().err().map(|e| format!("Не вдалося зберегти налаштування: {e}"));
                saved = now;
            } else {
                pending = now;
            }
        }
        if now - legion_at > LEGION_CHECK {
            legion_at = now;
            legion_space = platform::legion_space_running();
            if legion_space && s.config.lock().unwrap().block_legion_space { platform::close_legion_space(); }
        }
        let mut live = s.live.lock().unwrap();
        live.legion_space = legion_space;
        live.input = input;
        live.connected = connected;
        live.virtual_on = virtual_wanted.is_some() && error.is_none();
        live.error.clone_from(&error);
        live.game.clone_from(&auto.program);
        live.save_error.clone_from(&save_error);
        if refresh { live.diag = backend.diag(); }
    }
    backend.apply(&Output::default());
    let last = auto.to_save(&s.config.lock().unwrap());
    if last != saved { let _ = last.save(); }
    let _ = backend.set_virtual(None);
    s.stopped.store(true, Ordering::SeqCst);
}

/// Виконує дію кнопки з Пульта так само, як кнопки геймпада.
pub fn perform(e: Event) -> Option<String> {
    let mut error = None;
    handle(shared()?, e, &mut error);
    error
}

fn handle(s: &Shared, e: Event, error: &mut Option<String>) {
    match e {
        Event::Run { path, args } => *error = platform::run(&path, &args).err(),
        Event::ShowApp => platform::toggle_window(),
        Event::Keyboard => platform::toggle_keyboard(),
        Event::Panel => platform::toggle_panel(),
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

    /// Робочий стіл – 0, гра game.exe – пресет 2.
    fn setup() -> (Config, AutoSwitch) {
        let mut c = Config::default();
        c.presets[2].games = vec!["game.exe".into()];
        let a = AutoSwitch::new(&c);
        (c, a)
    }

    /// Програма втрималася на передньому плані.
    fn go(c: &mut Config, a: &mut AutoSwitch, exe: &str) -> usize {
        for _ in 0..3 { if let Some(i) = a.focus(c, exe) { c.active = i; } }
        c.active
    }

    fn pick(c: &mut Config, a: &mut AutoSwitch, i: usize) {
        c.active = i;
        a.manual(&c.presets[i].name);
    }

    #[test]
    fn game_switches_preset_and_back() {
        let (mut c, mut a) = setup();
        assert_eq!(go(&mut c, &mut a, "steam.exe"), 0);
        assert_eq!(go(&mut c, &mut a, "game.exe"), 2);
        assert_eq!(a.to_save(&c).active, 0);
        assert_eq!(go(&mut c, &mut a, "explorer.exe"), 0);
    }

    #[test]
    fn manual_choice_on_desktop_stays() {
        let (mut c, mut a) = setup();
        go(&mut c, &mut a, "game.exe");
        go(&mut c, &mut a, "explorer.exe");
        pick(&mut c, &mut a, 1);
        assert_eq!(go(&mut c, &mut a, "chrome.exe"), 1);
        assert_eq!(a.to_save(&c).active, 1);
        assert_eq!(go(&mut c, &mut a, "game.exe"), 2);
        assert_eq!(go(&mut c, &mut a, "explorer.exe"), 1);
    }

    #[test]
    fn manual_choice_in_game_is_remembered_for_it() {
        let (mut c, mut a) = setup();
        go(&mut c, &mut a, "game.exe");
        pick(&mut c, &mut a, 1);
        assert_eq!(go(&mut c, &mut a, "explorer.exe"), 0);
        assert_eq!(go(&mut c, &mut a, "game.exe"), 1);
    }

    #[test]
    fn choice_after_closed_game_is_not_tied_to_it() {
        let (mut c, mut a) = setup();
        go(&mut c, &mut a, "game.exe");
        assert_eq!(a.leave(&c), Some(0));
        c.active = 0;
        pick(&mut c, &mut a, 1);
        assert_eq!(go(&mut c, &mut a, "explorer.exe"), 1);
        assert_eq!(go(&mut c, &mut a, "game.exe"), 2);
    }

    #[test]
    fn brief_and_system_windows_are_ignored() {
        let (mut c, mut a) = setup();
        go(&mut c, &mut a, "game.exe");
        assert_eq!(a.focus(&c, "explorer.exe"), None);
        assert_eq!(a.focus(&c, "game.exe"), None);
        assert_eq!(go(&mut c, &mut a, "textinputhost.exe"), 2);
    }

    #[test]
    fn rename_keeps_choice() {
        let (mut c, mut a) = setup();
        c.presets[0].name = "Нова".into();
        a.renamed("Геймпад", "Нова");
        go(&mut c, &mut a, "game.exe");
        assert_eq!(go(&mut c, &mut a, "explorer.exe"), 0);
    }

    #[test]
    fn auto_switch_can_be_disabled() {
        let (mut c, mut a) = setup();
        c.auto_switch = false;
        assert_eq!(go(&mut c, &mut a, "game.exe"), 0);
        pick(&mut c, &mut a, 1);
        assert_eq!(go(&mut c, &mut a, "explorer.exe"), 1);
    }
}
