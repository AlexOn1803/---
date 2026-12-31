//! Праве меню: що на ньому є й що робить дотик. Малює `platform/windows/panel.rs`,
//! а залізом керує `platform/windows/hardware.rs`.
#![cfg_attr(not(windows), allow(dead_code))]

use crate::model::{Btn, Gyro, GyroMode};
use serde::{Deserialize, Serialize};

// ---------- живлення ----------

pub const QUIET: u32 = 1;
pub const BALANCED: u32 = 2;
pub const PERFORMANCE: u32 = 3;
pub const CUSTOM: u32 = 255;

/// Межі Legion Go S: SPL, SPPT, FPPT (звірено з Handheld Daemon і Legion Space).
pub const MIN_WATTS: u32 = 5;
pub fn max_watts(ac: bool) -> [u32; 3] { if ac { [40, 43, 53] } else { [33, 33, 43] } }

/// Нижче цього вентилятор не опускаємо, хоч би що намалювали: точки 10, 20 … 100 °C.
pub const FAN_FLOOR: [u8; 10] = [0, 0, 0, 0, 0, 25, 40, 55, 70, 85];

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Fan { #[default] Auto, Full, Curve }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Power {
    /// Людина щось вибрала в меню – повертаємо це після перезапуску, сну й зміни живлення.
    pub managed: bool,
    pub mode: u32,
    pub watts: [u32; 3],
    pub fan: Fan,
    pub curve: [u8; 10],
}

impl Default for Power {
    fn default() -> Self {
        // Крива – заводська для цієї лінійки.
        Power { managed: false, mode: BALANCED, watts: [15, 20, 25], fan: Fan::Auto,
            curve: [44, 48, 55, 60, 71, 79, 87, 87, 100, 100] }
    }
}

impl Power {
    /// Значення, які безпечно надсилати залізу.
    pub fn safe(&self, ac: bool) -> Power {
        let mut p = self.clone();
        if ![QUIET, BALANCED, PERFORMANCE, CUSTOM].contains(&p.mode) { p.mode = BALANCED; }
        for (w, max) in p.watts.iter_mut().zip(max_watts(ac)) { *w = (*w).clamp(MIN_WATTS, max); }
        p.watts[1] = p.watts[1].max(p.watts[0]);
        p.watts[2] = p.watts[2].max(p.watts[1]);
        let mut low = 0;
        for (v, floor) in p.curve.iter_mut().zip(FAN_FLOOR) {
            *v = (*v).clamp(floor, 100).max(low);
            low = *v;
        }
        p
    }

    /// Рухаємо один повзунок, інші підлаштовуються: SPL ≤ SPPT ≤ FPPT.
    pub fn set_watts(&mut self, i: usize, v: u32) {
        self.watts[i] = v;
        for k in i + 1..3 { self.watts[k] = self.watts[k].max(v); }
        for k in 0..i { self.watts[k] = self.watts[k].min(v); }
    }

    /// Гарячіше – не тихіше: сусідні точки підтягуються.
    pub fn set_curve(&mut self, i: usize, v: u8) {
        let v = v.clamp(FAN_FLOOR[i], 100);
        self.curve[i] = v;
        for k in i + 1..10 { self.curve[k] = self.curve[k].max(v); }
        for k in 0..i { self.curve[k] = self.curve[k].min(v).max(FAN_FLOOR[k]); }
    }
}

// ---------- стан і команди ----------

/// Що відомо про приставку. None – немає даних або не підтримується.
#[derive(Clone, Debug, Default)]
pub struct Hw {
    /// Стан уже прочитано.
    pub ready: bool,
    pub cpu: Option<f32>, pub gpu: Option<f32>, pub vram: Option<f32>, pub ram: Option<f32>,
    pub legion: bool, pub admin: bool,
    pub ac: bool, pub battery: Option<u8>,
    /// Скільки хвилин ще працюватиме від батареї, за оцінкою Windows.
    pub left: Option<u32>,
    /// Заряджати лише до 80 %.
    pub charge_limit: Option<bool>,
    /// Режим і вати, що справді діють.
    pub mode: Option<u32>, pub watts: Option<[u32; 3]>,
    pub temp: Option<u32>, pub fan_rpm: Option<u32>,
    /// Radeon Super Resolution. None – драйвер її не має.
    pub rsr: Option<bool>,
    pub brightness: Option<u8>, pub volume: Option<u8>, pub muted: bool,
    pub bluetooth: Option<bool>, pub wifi: Option<bool>,
    pub sizes: Vec<(u32, u32)>, pub size: (u32, u32),
    pub rates: Vec<u32>, pub rate: u32,
    /// 0 – вимкнено, 1–3 – профіль підсвітки.
    pub light: Option<u8>,
    pub touchpad: Option<bool>,
    /// Прочитати не можна, тож None – доки не вибрали в GoPad.
    pub touch_vibration: Option<bool>,
    /// Хвилини до сну контролера, 0 – не засинає.
    pub sleep: Option<u8>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Cmd {
    Power(Power),
    Brightness(u8), Volume(u8), Mute,
    Bluetooth(bool), Wifi(bool),
    Size(u32, u32), Rate(u32),
    Light(u8), Touchpad(bool), TouchVibration(bool), Sleep(u8), Rsr(bool), ChargeLimit(bool),
}

impl Hw {
    /// Показуємо результат одразу, не чекаючи відповіді заліза.
    pub fn assume(&mut self, c: &Cmd) {
        match c {
            Cmd::Power(p) => { self.mode = Some(p.mode); self.watts = Some(p.watts); }
            Cmd::Brightness(v) => self.brightness = Some(*v),
            Cmd::Volume(v) => { self.volume = Some(*v); self.muted = false; }
            Cmd::Mute => self.muted = !self.muted,
            Cmd::Bluetooth(on) => self.bluetooth = Some(*on),
            Cmd::Wifi(on) => self.wifi = Some(*on),
            Cmd::Size(w, h) => self.size = (*w, *h),
            Cmd::Rate(r) => self.rate = *r,
            Cmd::Light(n) => self.light = Some(*n),
            Cmd::Touchpad(on) => self.touchpad = Some(*on),
            Cmd::TouchVibration(on) => self.touch_vibration = Some(*on),
            Cmd::ChargeLimit(on) => self.charge_limit = Some(*on),
            Cmd::Rsr(on) => self.rsr = Some(*on),
            Cmd::Sleep(m) => self.sleep = Some(*m),
        }
    }
}

// ---------- елементи ----------

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Tab { #[default] Power, General, Pad, Quick, End }

pub const TABS: [(Tab, &str, &str); 5] = [(Tab::Power, "\u{EC4A}", "Потужність"), (Tab::General, "\u{E713}", "Загальні"),
    (Tab::Pad, "\u{E7FC}", "Контролер"), (Tab::Quick, "\u{E90F}", "Швидкі дії"), (Tab::End, "\u{E7E8}", "Живлення")];

/// Як завершити роботу приставки.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum End { Sleep, Lock, Restart, Off }

impl End {
    /// Незбережене в грі зникне, тож перепитуємо.
    pub fn risky(self) -> bool { matches!(self, End::Restart | End::Off) }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tile { Xbox, Remap, Minimize, Desktop, CloseApp, Tasks, Files, Keyboard, Shot, Mute, Wifi, Bluetooth, Esc, Switch, Full }

/// Значок (шрифт Windows «Segoe Fluent Icons») і підпис.
pub const TILES: [(Tile, &str, &str); 15] = [
    (Tile::Xbox, "\u{E7FC}", "Кнопка Xbox"), (Tile::Remap, "\u{E7E8}", "Кнопки GoPad"), (Tile::Minimize, "\u{E921}", "Alt+Esc"),
    (Tile::Desktop, "\u{E7F4}", "Робочий стіл"), (Tile::CloseApp, "\u{E8BB}", "Закрити (Alt+F4)"), (Tile::Tasks, "\u{E9D9}", "Диспетчер"),
    (Tile::Files, "\u{E8B7}", "Файли"), (Tile::Keyboard, "\u{E765}", "Клавіатура"), (Tile::Shot, "\u{E7A8}", "Знімок екрана"),
    (Tile::Mute, "\u{E74F}", "Без звуку"), (Tile::Wifi, "\u{E701}", "Wi-Fi"), (Tile::Bluetooth, "\u{E702}", "Bluetooth"),
    (Tile::Esc, "", "Esc"), (Tile::Switch, "\u{E7C4}", "Alt+Tab"), (Tile::Full, "\u{E740}", "Alt+Enter"),
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Slide { Watts(usize), Brightness, Volume, Sleep, Gyro }

#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Do(Cmd), Mode(u32), Fan(Fan), Preset(usize), Tile(Tile),
    Monitor(u8), Vibration(u8), Gyro(Gyro),
    OpenApp, Elevate, BlockLegion, End(End),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Body {
    Title(String),
    Heading(String),
    Note(String, bool),
    Gauge(&'static str, Option<f32>),
    /// Кнопка або частина перемикача; `on` – вибрано.
    Button { text: String, on: bool, act: Act },
    Toggle { text: String, on: bool, act: Act },
    Slider { name: &'static str, id: Slide, min: u32, max: u32, value: u32, unit: &'static str },
    Tile { icon: &'static str, text: &'static str, on: bool, act: Act },
    Curve([u8; 10]),
}

#[derive(Clone, Debug)]
pub struct Item { pub x: f32, pub y: f32, pub w: f32, pub h: f32, pub body: Body }

impl Item {
    pub fn has(&self, x: f32, y: f32) -> bool { x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h }
}

// Розміри в умовних точках: висота екрана – 800.
pub const HEIGHT: f32 = 800.0;
pub const WIDTH: f32 = 480.0;
pub const RAIL: f32 = 78.0;
pub const HEAD: f32 = 50.0;
const PAD: f32 = 14.0;
const GAP: f32 = 6.0;

pub struct View<'a> {
    pub hw: &'a Hw,
    pub power: &'a Power,
    pub presets: Vec<&'a str>,
    pub active: usize,
    pub enabled: bool,
    pub legion_space: bool,
    pub monitor: u8,
    pub vibration: u8,
    /// Увімкнено «Повну заміну»: гра бачить віртуальний геймпад.
    pub virtual_on: bool,
    pub gyro: &'a Gyro,
    /// Чекаємо на друге натискання.
    pub asked: Option<End>,
}

const READING: &str = "Читаю стан приставки…";

struct Column { items: Vec<Item>, y: f32 }

impl Column {
    const X: f32 = RAIL + PAD;
    const W: f32 = WIDTH - RAIL - PAD * 2.0;

    fn full(&mut self, h: f32, body: Body) {
        self.items.push(Item { x: Self::X, y: self.y, w: Self::W, h, body });
        self.y += h + GAP;
    }
    fn heading(&mut self, t: &str) { self.y += 8.0; self.full(24.0, Body::Heading(t.into())); }
    fn note(&mut self, t: &str, bad: bool) {
        let lines = t.chars().count().div_ceil(50) as f32;
        self.full(lines * 18.0 + 4.0, Body::Note(t.into(), bad));
    }
    fn button(&mut self, t: &str, act: Act) { self.full(46.0, Body::Button { text: t.into(), on: false, act }); }
    fn toggle(&mut self, t: &str, on: bool, act: Act) { self.full(48.0, Body::Toggle { text: t.into(), on, act }); }
    fn row(&mut self, h: f32, bodies: Vec<Body>) {
        let n = bodies.len().max(1) as f32;
        let w = (Self::W - GAP * (n - 1.0)) / n;
        for (i, body) in bodies.into_iter().enumerate() {
            self.items.push(Item { x: Self::X + i as f32 * (w + GAP), y: self.y, w, h, body });
        }
        self.y += h + GAP;
    }
    fn choice(&mut self, all: Vec<(String, bool, Act)>) {
        self.row(48.0, all.into_iter().map(|(text, on, act)| Body::Button { text, on, act }).collect());
    }
}

/// Вміст вкладки згори вниз і його повна висота.
pub fn build(tab: Tab, v: &View) -> (Vec<Item>, f32) {
    let mut c = Column { items: vec![], y: HEAD + 8.0 };
    let title = match tab { Tab::Power => "Потужність", Tab::General => "Загальні", Tab::Pad => "Контролер", Tab::Quick => "Швидкі дії", Tab::End => "Живлення" };
    c.full(30.0, Body::Title(title.into()));
    if v.legion_space { c.button("Legion Space теж відкривається. Вимкнути його", Act::BlockLegion); }
    if let Some(e) = &v.hw.error { c.note(e, true); }
    match tab {
        Tab::Power => power(&mut c, v),
        Tab::General => general(&mut c, v),
        Tab::Pad => pad(&mut c, v),
        Tab::End => end(&mut c, v),
        Tab::Quick => for row in TILES.chunks(3) {
            c.row(112.0, row.iter().map(|(t, icon, text)| Body::Tile { icon, text, act: Act::Tile(*t), on: match t {
                Tile::Remap => v.enabled,
                Tile::Mute => v.hw.muted,
                Tile::Wifi => v.hw.wifi == Some(true),
                Tile::Bluetooth => v.hw.bluetooth == Some(true),
                _ => false,
            } }).collect());
        },
    }
    (c.items, c.y + PAD)
}

fn power(c: &mut Column, v: &View) {
    let hw = v.hw;
    c.row(104.0, vec![Body::Gauge("CPU", hw.cpu), Body::Gauge("GPU", hw.gpu), Body::Gauge("VRAM", hw.vram), Body::Gauge("RAM", hw.ram)]);
    c.heading("Режим");
    if !hw.ready { return c.note(READING, false); }
    if !hw.legion { return c.note("Режими, вати й вентилятор доступні лише на Legion Go S.", false); }
    if !hw.admin {
        c.note("Змінювати потужність Windows дозволяє лише програмі з правами адміністратора.", false);
        return c.button("Перезапустити GoPad з правами", Act::Elevate);
    }
    let Some(mode) = hw.mode else { return c.note("Приставка не відповідає на запит режиму. Спробуйте відкрити меню ще раз.", true) };
    c.choice([(QUIET, "Тихий"), (BALANCED, "Баланс"), (PERFORMANCE, "Потужний"), (CUSTOM, "Свій")]
        .map(|(m, t)| (t.into(), m == mode, Act::Mode(m))).to_vec());
    if mode == CUSTOM {
        c.note(if hw.ac { "Живлення від мережі" } else { "Живлення від батареї: межі нижчі" }, false);
        let now = hw.watts.unwrap_or(v.power.watts);
        for (i, name) in ["SPL", "SPPT", "FPPT"].into_iter().enumerate() {
            let max = max_watts(hw.ac)[i];
            c.full(48.0, Body::Slider { name, id: Slide::Watts(i), min: MIN_WATTS, max, value: now[i].clamp(MIN_WATTS, max), unit: " Вт" });
        }
        c.note("SPL – постійно, SPPT – кілька хвилин, FPPT – короткий ривок.", false);
    }
    c.heading("Вентилятор");
    c.choice([(Fan::Auto, "Авто"), (Fan::Full, "Повна"), (Fan::Curve, "Своя крива")]
        .map(|(f, t)| (t.into(), f == v.power.fan, Act::Fan(f))).to_vec());
    if v.power.fan == Fan::Curve {
        c.full(190.0, Body::Curve(v.power.safe(true).curve));
        c.note("Тягніть точки вгору або вниз. Знизу температура, °C. Для гарячих точок є найменша швидкість.", false);
    }
}

fn general(c: &mut Column, v: &View) {
    let hw = v.hw;
    if !hw.ready { return c.note(READING, false); }
    let mut slide = |name, id, value: Option<u8>| if let Some(v) = value {
        c.full(48.0, Body::Slider { name, id, min: 0, max: 100, value: v as u32, unit: "" });
    };
    slide("Яскравість", Slide::Brightness, hw.brightness);
    slide("Гучність", Slide::Volume, hw.volume);
    if let Some(on) = hw.bluetooth { c.toggle("Bluetooth", on, Act::Do(Cmd::Bluetooth(!on))); }
    if let Some(on) = hw.wifi { c.toggle("Wi-Fi", on, Act::Do(Cmd::Wifi(!on))); }
    if !hw.sizes.is_empty() {
        c.heading("Роздільна здатність");
        c.choice(hw.sizes.iter().map(|s| (format!("{}×{}", s.0, s.1), *s == hw.size, Act::Do(Cmd::Size(s.0, s.1)))).collect());
    }
    if !hw.rates.is_empty() {
        c.heading("Частота екрана");
        c.choice(hw.rates.iter().map(|r| (format!("{r} Гц"), *r == hw.rate, Act::Do(Cmd::Rate(*r)))).collect());
    }
    c.heading("Монітор кадрів");
    c.choice([(3, "Усе"), (2, "Звичайний"), (1, "Простий"), (0, "Вимк.")].map(|(n, t)| (t.into(), n == v.monitor, Act::Monitor(n))).to_vec());
    if v.monitor > 0 && !hw.admin {
        c.note("Рахувати кадри Windows дозволяє лише програмі з правами адміністратора.", false);
        c.button("Перезапустити GoPad з правами", Act::Elevate);
    }
    if let Some(on) = hw.rsr {
        c.heading("Графіка");
        c.toggle("Radeon Super Resolution", on, Act::Do(Cmd::Rsr(!on)));
        c.note("Виберіть у грі меншу роздільність на весь екран, а драйвер її збільшить.", false);
    }
}

fn pad(c: &mut Column, v: &View) {
    c.heading("Пресет");
    for (i, name) in v.presets.iter().enumerate() {
        c.full(46.0, Body::Button { text: name.to_string(), on: i == v.active, act: Act::Preset(i) });
    }
    c.button("Налаштувати кнопки", Act::OpenApp);
    let hw = v.hw;
    if !hw.ready { return c.note(READING, false); }
    gyro(c, v);
    c.heading("Вібрація в іграх");
    if v.virtual_on {
        c.choice([(3, "Сильна"), (2, "Середня"), (1, "Слабка"), (0, "Вимк.")].map(|(n, t)| (t.into(), n == v.vibration, Act::Vibration(n))).to_vec());
    } else {
        c.note("Силу можна змінити, коли в налаштуваннях GoPad увімкнено «Повну заміну».", false);
    }
    if let Some(now) = hw.light {
        c.heading("Підсвітка стіків");
        c.choice([(1, "1"), (2, "2"), (3, "3"), (0, "Вимк.")].map(|(n, t)| (t.into(), n == now, Act::Do(Cmd::Light(n)))).to_vec());
    }
    if let Some(on) = hw.touchpad {
        c.heading("Сенсорна панель");
        c.toggle("Увімкнути сенсорну панель", on, Act::Do(Cmd::Touchpad(!on)));
        c.note("Вібрація панелі", false);
        c.choice([(true, "Увімкнути"), (false, "Вимкнути")]
            .map(|(on, t)| (t.into(), hw.touch_vibration == Some(on), Act::Do(Cmd::TouchVibration(on)))).to_vec());
    }
    if let Some(min) = hw.sleep {
        c.heading("Сон контролера");
        c.toggle("Засинати без дотиків", min > 0, Act::Do(Cmd::Sleep(if min > 0 { 0 } else { 15 })));
        if min > 0 { c.full(48.0, Body::Slider { name: "Через", id: Slide::Sleep, min: 5, max: 60, value: (min as u32).clamp(5, 60), unit: " хв" }); }
    }
    if hw.light.is_none() && hw.touchpad.is_none() { c.note("Контролер Legion Go S не відповідає, тож його налаштувань тут немає.", false); }
}

fn end(c: &mut Column, v: &View) {
    let hw = v.hw;
    for (e, text, sure) in [(End::Sleep, "Сон", ""), (End::Lock, "Заблокувати екран", ""),
        (End::Restart, "Перезавантажити", "Точно перезавантажити?"), (End::Off, "Вимкнути", "Точно вимкнути?")] {
        let asked = v.asked == Some(e);
        c.full(58.0, Body::Button { text: if asked { sure } else { text }.into(), on: asked, act: Act::End(e) });
    }
    c.note("Перезавантаження й вимкнення треба підтвердити другим дотиком.", false);
    let Some(b) = hw.battery else { return };
    c.heading("Батарея");
    c.note(&match hw.left {
        _ if hw.ac => format!("{b}%, працює від мережі"),
        Some(m) => format!("{b}%, вистачить приблизно на {} год {} хв", m / 60, m % 60),
        None => format!("{b}%"),
    }, false);
    if let Some(on) = hw.charge_limit {
        c.toggle("Заряджати лише до 80%", on, Act::Do(Cmd::ChargeLimit(!on)));
        c.note("Батарея довше служитиме, якщо приставка часто стоїть на зарядці.", false);
    } else if hw.legion && !hw.admin {
        c.note("Обмежити заряд до 80% можна лише з правами адміністратора.", false);
        c.button("Перезапустити GoPad з правами", Act::Elevate);
    }
}

/// Гіроскоп належить вибраному пресету.
fn gyro(c: &mut Column, v: &View) {
    let g = v.gyro;
    let with = |f: &dyn Fn(&mut Gyro)| { let mut n = g.clone(); f(&mut n); Act::Gyro(n) };
    c.heading("Гіроскоп");
    c.choice([(GyroMode::Off, "Вимк."), (GyroMode::Mouse, "Миша"), (GyroMode::Stick, "Правий стік")]
        .map(|(m, t)| (t.into(), m == g.mode, with(&|n| n.mode = m))).to_vec());
    if g.mode == GyroMode::Off { return; }
    if g.mode == GyroMode::Stick && !v.virtual_on { c.note("Для стіка потрібна «Повна заміна» в налаштуваннях GoPad.", true); }
    c.full(48.0, Body::Slider { name: "Чутливість", id: Slide::Gyro, min: 1, max: 100, value: g.speed, unit: "" });
    c.note("Коли працює", false);
    c.choice([(None, "Завжди"), (Some(Btn::LT), "З LT"), (Some(Btn::LB), "З LB"), (Some(Btn::Y1), "З Y1")]
        .map(|(b, t)| (t.into(), b == g.hold, with(&|n| n.hold = b))).to_vec());
    c.toggle("Навпаки ліворуч і праворуч", g.flip_x, with(&|n| n.flip_x = !n.flip_x));
    c.toggle("Навпаки вгору і вниз", g.flip_y, with(&|n| n.flip_y = !n.flip_y));
}

// ---------- монітор кадрів ----------

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frames { pub fps: f32, pub ms: f32, /// Кадри на секунду для 1 % найповільніших.
    pub low: Option<f32> }

/// Рядки монітора згори вниз. Чого не знаємо, того не показуємо.
pub fn monitor(level: u8, hw: &Hw, f: Option<Frames>) -> Vec<(&'static str, String)> {
    let mut r = vec![("FPS", f.map_or("–".into(), |f| format!("{:.0}", f.fps)))];
    let mut add = |min: u8, name, v: Option<String>| if level >= min { if let Some(v) = v { r.push((name, v)); } };
    let part = |v: Option<f32>| v.map(|v| format!("{:.0}%", v * 100.0));
    add(3, "Кадр", f.map(|f| format!("{:.1} мс", f.ms)));
    add(3, "1% low", f.and_then(|f| f.low).map(|l| format!("{l:.0}")));
    add(2, "GPU", part(hw.gpu));
    add(2, "CPU", part(hw.cpu));
    add(3, "VRAM", part(hw.vram));
    add(3, "RAM", part(hw.ram));
    add(3, "Темп.", hw.temp.map(|t| format!("{t}°")));
    add(3, "Вент.", hw.fan_rpm.map(|v| v.to_string()));
    add(2, "Батарея", hw.battery.map(|b| format!("{b}%")));
    r
}

// ---------- повзунки ----------

/// Доріжка повзунка: де починається й скільки займає.
pub fn track(i: &Item) -> (f32, f32) { (i.x + 92.0, i.w - 92.0 - 62.0) }

pub fn slide_at(i: &Item, x: f32) -> Option<(Slide, u32)> {
    let Body::Slider { id, min, max, .. } = i.body else { return None };
    let (from, len) = track(i);
    let k = ((x - from) / len).clamp(0.0, 1.0);
    let v = min + (k * (max - min) as f32).round() as u32;
    Some((id, if id == Slide::Sleep { (v + 2) / 5 * 5 } else { v }))
}

/// Поле графіка всередині елемента: x, y, ширина, висота.
pub fn plot(i: &Item) -> (f32, f32, f32, f32) { (i.x + 34.0, i.y + 12.0, i.w - 34.0 - 16.0, i.h - 38.0) }

/// Яку точку кривої взяли і яке значення під пальцем.
pub fn curve_at(i: &Item, x: f32, y: f32) -> (usize, u8) {
    let (px, py, pw, ph) = plot(i);
    let n = ((x - px) / pw * 9.0).round().clamp(0.0, 9.0) as usize;
    (n, ((1.0 - (y - py) / ph) * 100.0).round().clamp(0.0, 100.0) as u8)
}

/// Приклад стану: для перевірки вигляду без приставки.
#[cfg(any(test, debug_assertions))]
pub fn demo() -> Hw {
    Hw { ready: true, cpu: Some(0.38), gpu: Some(0.05), vram: Some(0.24), ram: Some(0.54), legion: true, admin: true, ac: true, battery: Some(80), left: Some(130), charge_limit: Some(true),
        mode: Some(CUSTOM), watts: Some([15, 30, 40]), temp: Some(67), fan_rpm: Some(3200), rsr: Some(false), brightness: Some(80), volume: Some(60), muted: false,
        bluetooth: Some(true), wifi: Some(true), sizes: vec![(1280, 800), (1600, 1000), (1920, 1200)], size: (1920, 1200),
        rates: vec![60, 120], rate: 120, light: Some(0), touchpad: Some(true), touch_vibration: Some(false), sleep: Some(5), error: None }
}

#[cfg(test)]
mod tests {
    use super::*;

    static GYRO: Gyro = Gyro { mode: GyroMode::Mouse, speed: 50, hold: None, flip_x: false, flip_y: false };

    fn view<'a>(hw: &'a Hw, p: &'a Power) -> View<'a> {
        View { hw, power: p, presets: vec!["Геймпад", "Стіл"], active: 0, enabled: true, legion_space: true,
            monitor: 3, vibration: 3, virtual_on: true, gyro: &GYRO, asked: None }
    }

    #[test]
    fn dangerous_values_never_reach_hardware() {
        let p = Power { mode: 77, watts: [90, 1, 0], curve: [0; 10], ..Default::default() };
        let s = p.safe(true);
        assert_eq!((s.mode, s.watts), (BALANCED, [40, 40, 40]));
        assert_eq!(s.curve, FAN_FLOOR);
        assert_eq!(p.safe(false).watts, [33, 33, 33]);
        let jagged = Power { curve: [90, 0, 0, 0, 0, 0, 0, 0, 0, 255], ..Default::default() }.safe(true).curve;
        assert!(jagged.windows(2).all(|w| w[0] <= w[1]) && jagged[9] == 100);
    }

    #[test]
    fn watts_push_each_other() {
        let mut p = Power { watts: [15, 20, 25], ..Default::default() };
        p.set_watts(0, 30);
        assert_eq!(p.watts, [30, 30, 30]);
        p.set_watts(2, 10);
        assert_eq!(p.watts, [10, 10, 10]);
    }

    #[test]
    fn curve_stays_monotonic_above_floor() {
        let mut p = Power::default();
        p.set_curve(9, 0);
        assert_eq!(p.curve[9], FAN_FLOOR[9]);
        p.set_curve(2, 90);
        assert!(p.curve.windows(2).all(|w| w[0] <= w[1]));
        assert_eq!(p.curve[3], 90);
        p.set_curve(9, 85);
        assert_eq!(p.safe(true).curve, p.curve);
    }

    #[test]
    fn items_fit_and_do_not_overlap() {
        let (hw, p) = (demo(), Power { fan: Fan::Curve, ..Default::default() });
        for (t, ..) in TABS {
            let (items, h) = build(t, &view(&hw, &p));
            for (i, a) in items.iter().enumerate() {
                assert!(a.x >= RAIL && a.x + a.w <= WIDTH && a.y + a.h <= h);
                for b in &items[i + 1..] {
                    assert!(a.x + a.w <= b.x + 0.01 || b.x + b.w <= a.x + 0.01 || a.y + a.h <= b.y || b.y + b.h <= a.y, "{a:?} {b:?}");
                }
            }
        }
    }

    #[test]
    fn power_is_hidden_without_rights_or_on_other_devices() {
        let p = Power::default();
        for (legion, admin) in [(false, true), (true, false)] {
            let hw = Hw { legion, admin, ..demo() };
            let (items, _) = build(Tab::Power, &view(&hw, &p));
            assert!(!items.iter().any(|i| matches!(i.body, Body::Slider { .. } | Body::Button { act: Act::Mode(_) | Act::Fan(_), .. })));
        }
    }

    #[test]
    fn monitor_shows_only_what_is_known() {
        let f = Some(Frames { fps: 59.6, ms: 16.8, low: None });
        assert_eq!(monitor(1, &demo(), f), [("FPS", "60".to_string())]);
        assert_eq!(monitor(3, &demo(), f).len(), 9);
        assert_eq!(monitor(3, &Hw::default(), None), [("FPS", "–".to_string())]);
    }

    #[test]
    fn restart_asks_first_and_time_left_only_on_battery() {
        let p = Power::default();
        let texts = |hw: &Hw, asked| build(Tab::End, &View { asked, ..view(hw, &p) }).0.into_iter()
            .filter_map(|i| match i.body { Body::Button { text, .. } | Body::Note(text, _) => Some(text), _ => None }).collect::<Vec<_>>().join("|");
        assert!(End::Off.risky() && End::Restart.risky() && !End::Sleep.risky() && !End::Lock.risky());
        assert!(texts(&demo(), Some(End::Off)).contains("Точно вимкнути?") && !texts(&demo(), None).contains("Точно"));
        assert!(!texts(&demo(), None).contains("2 год") && texts(&Hw { ac: false, ..demo() }, None).contains("2 год 10 хв"));
    }

    #[test]
    fn slider_and_curve_read_the_finger() {
        let (hw, p) = (demo(), Power { fan: Fan::Curve, ..Default::default() });
        let (items, _) = build(Tab::Power, &view(&hw, &p));
        let s = items.iter().find(|i| matches!(i.body, Body::Slider { .. })).unwrap();
        let (from, len) = track(s);
        assert_eq!(slide_at(s, from - 50.0), Some((Slide::Watts(0), 5)));
        assert_eq!(slide_at(s, from + len + 50.0), Some((Slide::Watts(0), 40)));
        let c = items.iter().find(|i| matches!(i.body, Body::Curve(_))).unwrap();
        let (x, y, w, h) = plot(c);
        assert_eq!(curve_at(c, x + w, y), (9, 100));
        assert_eq!(curve_at(c, x, y + h), (0, 0));
    }
}
