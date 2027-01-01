//! Пульт – панель праворуч: що на ньому є й що робить дотик. Малює `platform/windows/panel.rs`,
//! а залізом керує `platform/windows/hardware.rs`.
#![cfg_attr(not(windows), allow(dead_code))]

use crate::links::{key_ok, Dev, LinkCmd, Links, Lock, Net, Prompt};
use crate::model::{Action, Btn, Gyro, GyroMode};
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
    /// Батарея зараз заряджається.
    pub charging: bool,
    /// Що відповіла приставка на зміну ліміту: для пошуку несправності.
    pub charge_info: String,
    /// Режим і вати, що справді діють.
    pub mode: Option<u32>, pub watts: Option<[u32; 3]>,
    pub temp: Option<u32>, pub fan_rpm: Option<u32>,
    /// Radeon Super Resolution. None – драйвер її не має.
    pub rsr: Option<bool>,
    pub brightness: Option<u8>, pub volume: Option<u8>, pub muted: bool,
    /// Програми, що мають звук.
    pub sounds: Vec<Sound>,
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

/// Гучність однієї програми.
#[derive(Clone, Debug, PartialEq)]
pub struct Sound { pub id: u32, pub name: String, pub volume: u8, pub muted: bool }

/// Раніше «Гучність програм» відкривала цю сторінку Windows; у налаштуваннях людей лишилася саме вона.
pub const MIXER: &str = "ms-settings:apps-volume";

#[derive(Clone, Debug, PartialEq)]
pub enum Cmd {
    Power(Power),
    Brightness(u8), Volume(u8), Mute, AppVolume(u32, u8), AppMute(u32, bool),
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
            Cmd::AppVolume(id, v) => if let Some(s) = self.sounds.iter_mut().find(|s| s.id == *id) { (s.volume, s.muted) = (*v, false); },
            Cmd::AppMute(id, on) => if let Some(s) = self.sounds.iter_mut().find(|s| s.id == *id) { s.muted = *on; },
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

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Tile { Xbox, Remap, Minimize, Desktop, CloseApp, Tasks, Files, Keyboard, Shot, Mute, Wifi, Bluetooth, Esc, Switch, Full }

/// Значок (шрифт Windows «Segoe Fluent Icons») і підпис.
pub const TILES: [(Tile, &str, &str); 15] = [
    (Tile::Xbox, "\u{E7FC}", "Кнопка Xbox"), (Tile::Remap, "\u{E7E8}", "Кнопки GoPad"), (Tile::Minimize, "\u{E921}", "Alt+Esc"),
    (Tile::Desktop, "\u{E7F4}", "Робочий стіл"), (Tile::CloseApp, "\u{E8BB}", "Закрити (Alt+F4)"), (Tile::Tasks, "\u{E9D9}", "Диспетчер"),
    (Tile::Files, "\u{E8B7}", "Файли"), (Tile::Keyboard, "\u{E765}", "Клавіатура"), (Tile::Shot, "\u{E7A8}", "Знімок екрана"),
    (Tile::Mute, "\u{E74F}", "Без звуку"), (Tile::Wifi, "\u{E701}", "Wi-Fi"), (Tile::Bluetooth, "\u{E702}", "Bluetooth"),
    (Tile::Esc, "", "Esc"), (Tile::Switch, "\u{E7C4}", "Alt+Tab"), (Tile::Full, "\u{E740}", "Alt+Enter"),
];

/// Кнопка швидкого доступу: стандартна або власна.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Quick {
    Std(Tile),
    /// Порожня назва – показуємо саму дію.
    Own { name: String, action: Action },
}

impl Quick {
    pub fn standard() -> Vec<Quick> { TILES.iter().map(|t| Quick::Std(t.0)).collect() }

    fn own(name: &str, action: Action) -> Quick { Quick::Own { name: name.into(), action } }

    pub fn label(&self) -> String {
        match self {
            Quick::Std(t) => TILES.iter().find(|x| x.0 == *t).map_or("", |x| x.2).into(),
            Quick::Own { name, .. } if !name.trim().is_empty() => name.trim().into(),
            Quick::Own { action: Action::Preset(p), .. } => p.clone(),
            Quick::Own { action, .. } => action.label(),
        }
    }

    pub fn icon(&self) -> &'static str {
        match self {
            Quick::Std(t) => TILES.iter().find(|x| x.0 == *t).map_or("", |x| x.1),
            Quick::Own { action, .. } => match action {
                Action::Keys(_) => "\u{EDA7}",
                Action::Run { path, .. } if path == MIXER => "\u{E9E9}",
                Action::Run { path, .. } if path.starts_with("http") => "\u{E774}",
                Action::Run { .. } => "\u{E768}",
                Action::Preset(_) | Action::NextPreset => "\u{E7FC}",
                _ => "\u{E734}",
            },
        }
    }

    /// Дію ще не вибрано: така кнопка нічого не робила б.
    pub fn is_empty(&self) -> bool {
        match self {
            Quick::Own { action: Action::Keys(k), .. } => k.is_empty(),
            Quick::Own { action: Action::Run { path, .. }, .. } => path.trim().is_empty(),
            _ => false,
        }
    }
}

/// Набрана адреса сайту без «https://» теж має відкритися.
pub fn target(typed: &str) -> String {
    let t = typed.trim().trim_matches('"');
    let host = t.split('/').next().unwrap_or("");
    let file = ["exe", "bat", "cmd", "lnk", "msc", "url"].iter().any(|e| host.to_lowercase().ends_with(&format!(".{e}")));
    let site = !t.contains([':', '\\', ' ']) && !file && host.contains('.') && !host.starts_with('.') && !host.ends_with('.');
    if site { format!("https://{t}") } else { t.into() }
}

/// Сторінка всередині Пульта.
#[derive(Clone, Debug, PartialEq)]
pub enum Page {
    Nets,
    Net(Vec<u8>),
    /// Введення пароля.
    Key(Vec<u8>),
    Devs,
    Dev(String),
    /// Зміна кнопок швидкого доступу.
    /// Гучність окремих програм.
    Mixer,
    Tiles, Add, Tile(usize), Keys(usize), Run(usize), Name(usize),
}

impl Page {
    /// Який пошук потрібен: true – Wi-Fi, false – Bluetooth.
    pub fn radio(&self) -> Option<bool> {
        match self {
            Page::Nets | Page::Net(_) | Page::Key(_) => Some(true),
            Page::Devs | Page::Dev(_) => Some(false),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Slide { Watts(usize), Brightness, Volume, App(u32), Sleep, Gyro }

#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Do(Cmd), Mode(u32), Fan(Fan), Preset(usize), Tile(Tile), Own(Action),
    Monitor(u8), Vibration(u8), Gyro(Gyro),
    OpenApp, Elevate, BlockLegion, End(End),
    /// Відкрити сторінку Wi-Fi чи Bluetooth; None – назад до плиток.
    Page(Option<Page>),
    Link(LinkCmd),
    /// Почати вводити текст, показати або сховати його, підтвердити.
    Type, Reveal, Submit,
    /// Правка кнопок: пересунути на місце, прибрати, додати, повернути стандартні.
    TileMove(usize, usize), TileDrop(usize), TileAdd(Quick), TileReset,
    /// Додати або прибрати клавішу зі сполучення; вибрати програму на диску.
    TileKey(usize, &'static str), TileFile(usize),
    /// Сторінка параметрів Windows.
    Settings(&'static str),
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
    Tile { icon: &'static str, text: String, on: bool, act: Act },
    Curve([u8; 10]),
    /// Рядок списку: значок, назва й пояснення під нею.
    Link { icon: &'static str, text: String, sub: String, on: bool, act: Act },
    /// Поле введення.
    Field(String),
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
    /// Ліміт заряду, вибраний людиною.
    pub charge_wanted: Option<bool>,
    /// Увімкнено «Повну заміну»: гра бачить віртуальний геймпад.
    pub virtual_on: bool,
    pub gyro: &'a Gyro,
    /// Чекаємо на друге натискання.
    pub asked: Option<End>,
    pub page: Option<&'a Page>,
    pub links: &'a Links,
    /// Набраний пароль або код і чи показувати його.
    pub typed: &'a str,
    pub reveal: bool,
    pub tiles: &'a [Quick],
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
    /// Однакові клітинки по `n` у ряд; останній ряд може бути неповним.
    fn grid(&mut self, n: usize, h: f32, bodies: Vec<Body>) {
        let w = (Self::W - GAP * (n as f32 - 1.0)) / n as f32;
        let count = bodies.len();
        for (i, body) in bodies.into_iter().enumerate() {
            self.items.push(Item { x: Self::X + (i % n) as f32 * (w + GAP), y: self.y + (i / n) as f32 * (h + GAP), w, h, body });
        }
        self.y += count.div_ceil(n) as f32 * (h + GAP);
    }
    fn choice(&mut self, all: Vec<(String, bool, Act)>) {
        self.row(48.0, all.into_iter().map(|(text, on, act)| Body::Button { text, on, act }).collect());
    }
}

/// Вміст вкладки згори вниз і його повна висота.
pub fn build(tab: Tab, v: &View) -> (Vec<Item>, f32) {
    let mut c = Column { items: vec![], y: HEAD + 8.0 };
    if let Some(p) = v.page {
        page(&mut c, v, p);
        return (c.items, c.y + PAD);
    }
    let title = match tab { Tab::Power => "Потужність", Tab::General => "Загальні", Tab::Pad => "Контролер", Tab::Quick => "Швидкі дії", Tab::End => "Живлення" };
    c.full(30.0, Body::Title(title.into()));
    if v.legion_space { c.button("Legion Space теж відкривається. Вимкнути його", Act::BlockLegion); }
    if let Some(e) = &v.hw.error { c.note(e, true); }
    match tab {
        Tab::Power => power(&mut c, v),
        Tab::General => general(&mut c, v),
        Tab::Pad => pad(&mut c, v),
        Tab::End => end(&mut c, v),
        Tab::Quick => {
            tiles(&mut c, v, |_, q| match q { Quick::Std(t) => Act::Tile(*t), Quick::Own { action, .. } => Act::Own(action.clone()) });
            c.button("Змінити кнопки", Act::Page(Some(Page::Tiles)));
        }
    }
    (c.items, c.y + PAD)
}

fn tiles(c: &mut Column, v: &View, act: impl Fn(usize, &Quick) -> Act) {
    let all: Vec<_> = v.tiles.iter().enumerate().map(|(i, q)| Body::Tile { icon: q.icon(), text: q.label(), act: act(i, q), on: match q {
        Quick::Std(Tile::Remap) => v.enabled,
        Quick::Std(Tile::Mute) => v.hw.muted,
        Quick::Std(Tile::Wifi) => v.hw.wifi == Some(true),
        Quick::Std(Tile::Bluetooth) => v.hw.bluetooth == Some(true),
        Quick::Own { action: Action::Preset(p), .. } => v.presets.get(v.active) == Some(&p.as_str()),
        _ => false,
    } }).collect();
    c.grid(3, 112.0, all);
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
    if hw.volume.is_some() { c.button("Гучність програм", Act::Page(Some(Page::Mixer))); }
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
    if let Some(real) = hw.charge_limit {
        let on = v.charge_wanted.unwrap_or(real);
        c.toggle("Заряджати лише до 80%", on, Act::Do(Cmd::ChargeLimit(!on)));
        c.note("Батарея довше служитиме, якщо приставка часто стоїть на зарядці.", false);
        if on && hw.charging && b >= 84 {
            c.note(&format!("Ліміт не діє: батарея заряджається далі. Код: {}", hw.charge_info), true);
        } else if on != real {
            c.note(&format!("Команду надіслано, але приставка її не підтвердила. Чи діє ліміт, буде видно на зарядці. Код: {}", hw.charge_info), false);
        }
    } else if hw.legion && !hw.admin {
        c.note("Обмежити заряд до 80% можна лише з правами адміністратора.", false);
        c.button("Перезапустити GoPad з правами", Act::Elevate);
    }
}

// ---------- зміна кнопок ----------

fn edit_tiles(c: &mut Column, v: &View, p: &Page) {
    let button = |text: &str, act| Body::Button { text: text.into(), on: false, act };
    let i = match p {
        Page::Tiles => {
            c.note("Торкніться кнопки, щоб пересунути, змінити або прибрати її.", false);
            tiles(c, v, |i, _| Act::Page(Some(Page::Tile(i))));
            c.full(46.0, Body::Button { text: "+  Додати кнопку".into(), on: true, act: Act::Page(Some(Page::Add)) });
            if TILES.iter().any(|t| !v.tiles.contains(&Quick::Std(t.0))) { c.button("Повернути всі стандартні", Act::TileReset); }
            return;
        }
        Page::Add => {
            c.heading("Своя кнопка");
            c.row(46.0, vec![button("Клавіші", Act::TileAdd(Quick::own("", Action::Keys(vec![])))),
                button("Програма або сайт", Act::TileAdd(Quick::own("", Action::Run { path: String::new(), args: String::new() })))]);
            // Те, що вже є на екрані, вдруге не пропонуємо.
            let mut part = |title: &str, all: Vec<Quick>| {
                let left: Vec<_> = all.into_iter().filter(|q| !v.tiles.contains(q)).map(|q| button(&q.label(), Act::TileAdd(q))).collect();
                if !left.is_empty() { c.heading(title); c.grid(2, 46.0, left); }
            };
            part("Стандартні", Quick::standard());
            part("Пресети", [Quick::own("", Action::NextPreset)].into_iter()
                .chain(v.presets.iter().map(|p| Quick::own("", Action::Preset(p.to_string())))).collect());
            part("Програми", crate::keys::READY.iter().filter(|r| !r.1.contains("shutdown"))
                .map(|(n, path, args)| Quick::own(n, Action::Run { path: path.to_string(), args: args.to_string() })).collect());
            part("Сполучення клавіш", crate::keys::SHORTCUTS.iter().map(|(n, k)| Quick::own(n, Action::keys(k))).collect());
            return;
        }
        Page::Tile(i) | Page::Keys(i) | Page::Run(i) | Page::Name(i) => *i,
        _ => return,
    };
    let Some(q) = v.tiles.get(i) else { return c.note("Цієї кнопки вже немає.", false) };
    match (p, q) {
        (Page::Keys(_), Quick::Own { action: Action::Keys(chosen), .. }) => {
            c.note("Виберіть клавіші: вони натиснуться разом.", false);
            let rows = [&["Ctrl", "Shift", "Alt", "Win"][..]];
            let key = |k: &'static crate::keys::Key| Body::Button { text: k.name.into(), on: chosen.iter().any(|c| c == k.name), act: Act::TileKey(i, k.name) };
            c.grid(4, 44.0, rows[0].iter().filter_map(|n| crate::keys::find(n)).map(key).collect());
            c.y += 6.0;
            let (long, short): (Vec<_>, Vec<_>) = crate::keys::all().filter(|k| !rows[0].contains(&k.name)).partition(|k| k.name.chars().count() > 5);
            c.grid(6, 44.0, short.into_iter().map(key).collect());
            c.y += 6.0;
            c.grid(2, 44.0, long.into_iter().map(key).collect());
        }
        (Page::Run(_), _) => {
            c.note("Адреса сайту або шлях до програми:", false);
            field(c, v, false);
            c.button("Готово", Act::Submit);
            c.button("Вибрати програму на диску…", Act::TileFile(i));
        }
        (Page::Name(_), _) => {
            field(c, v, false);
            c.button("Готово", Act::Submit);
        }
        _ => {
            if let Quick::Own { action, .. } = q {
                c.note(&action.label(), false);
                match action {
                    Action::Keys(_) => c.button("Вибрати клавіші", Act::Page(Some(Page::Keys(i)))),
                    Action::Run { .. } => c.button("Змінити програму або сайт", Act::Page(Some(Page::Run(i)))),
                    _ => {}
                }
                c.button("Перейменувати", Act::Page(Some(Page::Name(i))));
            }
            c.heading("Місце");
            let last = v.tiles.len() - 1;
            c.row(46.0, vec![button("‹  Раніше", Act::TileMove(i, i.saturating_sub(1))), button("Далі  ›", Act::TileMove(i, (i + 1).min(last)))]);
            c.row(46.0, vec![button("На початок", Act::TileMove(i, 0)), button("У кінець", Act::TileMove(i, last))]);
            c.note(&format!("Зараз {} із {}", i + 1, last + 1), false);
            c.button("Прибрати кнопку", Act::TileDrop(i));
        }
    }
}

// ---------- Wi-Fi і Bluetooth ----------

fn page(c: &mut Column, v: &View, p: &Page) {
    let l = v.links;
    let (back, title) = match p {
        Page::Nets => (None, "Wi-Fi".to_string()),
        Page::Devs => (None, "Bluetooth".to_string()),
        Page::Net(s) | Page::Key(s) => (Some(Page::Nets), String::from_utf8_lossy(s).into_owned()),
        Page::Mixer => (None, "Гучність програм".to_string()),
        Page::Tiles => (None, "Зміна кнопок".to_string()),
        Page::Add => (Some(Page::Tiles), "Нова кнопка".to_string()),
        Page::Tile(i) => (Some(Page::Tiles), v.tiles.get(*i).map(Quick::label).unwrap_or_default()),
        Page::Keys(i) => (Some(Page::Tile(*i)), v.tiles.get(*i).map(Quick::label).unwrap_or_default()),
        Page::Run(i) => (Some(Page::Tile(*i)), "Програма або сайт".to_string()),
        Page::Name(i) => (Some(Page::Tile(*i)), "Назва кнопки".to_string()),
        Page::Dev(id) => (Some(Page::Devs), l.devs.iter().find(|d| d.id == *id).map_or("Пристрій".into(), |d| d.name.clone())),
    };
    c.button("‹  Назад", Act::Page(back));
    c.full(30.0, Body::Title(title));
    if p.radio().is_some() { if let Some(e) = &l.error { c.note(e, true); } }
    match p {
        Page::Nets => nets(c, v),
        Page::Net(s) => match l.nets.iter().find(|n| n.ssid == *s) {
            Some(n) => net(c, l, n),
            None => c.note("Мережі вже не видно.", false),
        },
        Page::Key(s) => {
            c.note("Пароль мережі:", false);
            field(c, v, true);
            if !key_ok(v.typed) { c.note("У паролі щонайменше 8 символів.", false); }
            else { c.button("Підключитися", Act::Submit); }
            if l.nets.iter().any(|n| n.ssid == *s && n.profile.is_some()) { c.button("Забути мережу", Act::Link(LinkCmd::Forget(s.clone()))); }
        }
        Page::Devs => devs(c, v),
        Page::Dev(id) => match l.devs.iter().find(|d| d.id == *id) {
            Some(d) => dev(c, l, d),
            None => c.note("Пристрою вже не видно.", false),
        },
        Page::Mixer => mixer(c, v.hw),
        _ => edit_tiles(c, v, p),
    }
}

fn mixer(c: &mut Column, hw: &Hw) {
    if !hw.ready { return c.note(READING, false); }
    let mut line = |name: &str, id, volume: u8, muted, mute| {
        c.note(name, false);
        let (w, h) = (52.0, 48.0);
        let slider = Body::Slider { name: "", id, min: 0, max: 100, value: volume as u32, unit: "" };
        let icon = if muted { "\u{E74F}" } else { "\u{E767}" };
        let button = Body::Link { icon, text: String::new(), sub: String::new(), on: muted, act: Act::Do(mute) };
        c.items.push(Item { x: Column::X, y: c.y, w, h, body: button });
        c.items.push(Item { x: Column::X + w + GAP, y: c.y, w: Column::W - w - GAP, h, body: slider });
        c.y += h + GAP;
    };
    if let Some(v) = hw.volume { line("Загальна", Slide::Volume, v, hw.muted, Cmd::Mute); }
    for s in &hw.sounds {
        let name: String = s.name.chars().take(48).collect();
        line(&name, Slide::App(s.id), s.volume, s.muted, Cmd::AppMute(s.id, !s.muted));
    }
    if hw.sounds.is_empty() { c.note("Зараз жодна програма не відтворює звук. Увімкніть його, і програма зʼявиться тут.", false); }
    c.button("Параметри звуку Windows", Act::Settings("ms-settings:sound"));
}

fn field(c: &mut Column, v: &View, secret: bool) {
    let shown = if secret && !v.reveal { "•".repeat(v.typed.chars().count()) } else { v.typed.into() };
    c.full(52.0, Body::Field(shown));
    if secret { c.toggle("Показати пароль", v.reveal, Act::Reveal); }
}

/// Перемикач зверху сторінки. false – далі показувати нема чого.
fn radio(c: &mut Column, v: &View, name: &str, state: Option<bool>, act: fn(bool) -> Cmd) -> bool {
    match state {
        Some(on) => c.toggle(name, on, Act::Do(act(!on))),
        None if v.hw.ready => c.note("Windows не бачить цього пристрою.", true),
        None => c.note(READING, false),
    }
    if let Some(e) = &v.hw.error { c.note(e, true); }
    state == Some(true)
}

/// Рядок списку й кнопка «…» з подробицями, якщо вони є.
fn line(c: &mut Column, body: Body, more: Option<Page>) {
    const MORE: f32 = 48.0;
    let w = if more.is_some() { Column::W - MORE - GAP } else { Column::W };
    c.items.push(Item { x: Column::X, y: c.y, w, h: 56.0, body });
    if let Some(p) = more {
        c.items.push(Item { x: Column::X + w + GAP, y: c.y, w: MORE, h: 56.0, body: Body::Button { text: "…".into(), on: false, act: Act::Page(Some(p)) } });
    }
    c.y += 56.0 + GAP;
}

fn search(c: &mut Column, l: &Links, settings: &'static str) {
    c.y += 4.0;
    c.row(46.0, vec![
        Body::Button { text: if l.searching { "Шукаю…" } else { "Шукати знову" }.into(), on: false, act: Act::Link(LinkCmd::Search) },
        Body::Button { text: "Параметри Windows".into(), on: false, act: Act::Settings(settings) },
    ]);
}

const WIFI_SETTINGS: &str = "ms-settings:network-wifi";

fn nets(c: &mut Column, v: &View) {
    let l = v.links;
    if !radio(c, v, "Wi-Fi", v.hw.wifi, Cmd::Wifi) { return; }
    if l.denied {
        c.note("Windows показує мережі лише програмам, яким дозволено розташування. Увімкніть «Служби розташування» і доступ для класичних програм.", true);
        return c.button("Відкрити цей дозвіл", Act::Settings("ms-settings:privacy-location"));
    }
    for n in &l.nets {
        let name = n.name();
        let busy = l.busy.as_ref() == Some(&name);
        let sub = if busy { "Підключаюся…" } else if n.connected { "Підключено" } else if n.profile.is_some() { "Збережена" }
            else { match n.lock { Lock::Open | Lock::Owe => "Без пароля", Lock::Other => "Через параметри Windows", _ => "Потрібен пароль" } };
        let icon = ["\u{E872}", "\u{E873}", "\u{E874}", "\u{E701}"][(n.signal / 25).min(3) as usize];
        let act = if n.connected { Act::Page(Some(Page::Net(n.ssid.clone()))) }
            else if n.profile.is_some() || !n.lock.needs_key() && n.lock != Lock::Other { Act::Link(LinkCmd::Join(n.ssid.clone(), None)) }
            else if n.lock == Lock::Other { Act::Settings(WIFI_SETTINGS) }
            else { Act::Page(Some(Page::Key(n.ssid.clone()))) };
        let more = (n.connected || n.profile.is_some()).then(|| Page::Net(n.ssid.clone()));
        line(c, Body::Link { icon, text: name, sub: sub.into(), on: n.connected, act }, more);
    }
    if l.nets.is_empty() && !l.searching { c.note("Мереж поруч не знайдено.", false); }
    search(c, l, WIFI_SETTINGS);
}

fn net(c: &mut Column, l: &Links, n: &Net) {
    let s = || n.ssid.clone();
    c.note(&format!("{}. Сигнал {}%", if l.busy.as_ref() == Some(&n.name()) { "Підключаюся…" } else if n.connected { "Підключено" } else { "Не підключено" }, n.signal), false);
    if n.connected { c.button("Відʼєднатися", Act::Link(LinkCmd::Leave)); }
    else { c.button("Підключитися", Act::Link(LinkCmd::Join(s(), None))); }
    if n.lock.needs_key() { c.button("Ввести інший пароль", Act::Page(Some(Page::Key(s())))); }
    if n.profile.is_some() { c.button("Забути мережу", Act::Link(LinkCmd::Forget(s()))); }
}

fn devs(c: &mut Column, v: &View) {
    let l = v.links;
    if !radio(c, v, "Bluetooth", v.hw.bluetooth, Cmd::Bluetooth) { return; }
    let answer = |c: &mut Column, yes: &str, act: Act| c.row(46.0, vec![
        Body::Button { text: yes.into(), on: true, act },
        Body::Button { text: "Скасувати".into(), on: false, act: Act::Link(LinkCmd::Answer(false)) },
    ]);
    match &l.prompt {
        Some(Prompt::Match(pin)) => {
            c.note("На пристрої показано той самий код?", false);
            c.full(34.0, Body::Title(pin.clone()));
            answer(c, "Так", Act::Link(LinkCmd::Answer(true)));
        }
        Some(Prompt::Show(pin)) => {
            c.note("Наберіть цей код на пристрої та натисніть на ньому Enter:", false);
            c.full(34.0, Body::Title(pin.clone()));
        }
        Some(Prompt::Enter) => {
            c.note("Введіть код пристрою. Часто це 0000 або 1234.", false);
            field(c, v, false);
            answer(c, "Готово", Act::Submit);
        }
        None => {}
    }
    for paired in [true, false] {
        let some: Vec<&Dev> = l.devs.iter().filter(|d| d.paired == paired).collect();
        if paired && some.is_empty() { continue; }
        c.heading(if paired { "Ваші пристрої" } else { "Поруч" });
        for d in some {
            let icon = match d.class { 1 => "\u{E7F4}", 2 => "\u{E8EA}", 4 => "\u{E7F6}", 5 => "\u{E962}", _ => "\u{E702}" };
            let sub = if l.busy.as_ref() == Some(&d.id) { "Підключаюся…" } else if d.connected { "Підключено" }
                else if d.paired { "Не підключено" } else { "Натисніть, щоб підключити" };
            let more = d.paired.then(|| Page::Dev(d.id.clone()));
            let act = if !d.paired { Act::Link(LinkCmd::Pair(d.id.clone())) }
                else if d.connected { Act::Page(more.clone()) } else { Act::Link(LinkCmd::Link(d.id.clone(), true)) };
            line(c, Body::Link { icon, text: d.name.clone(), sub: sub.into(), on: d.connected, act }, more);
        }
    }
    c.note("Нового пристрою немає? Увімкніть на ньому режим зʼєднання.", false);
    search(c, l, "ms-settings:bluetooth");
}

fn dev(c: &mut Column, l: &Links, d: &Dev) {
    c.note(if l.busy.as_ref() == Some(&d.id) { "Зачекайте…" } else if d.connected { "Підключено" } else { "Не підключено" }, false);
    let link = |on| Act::Link(LinkCmd::Link(d.id.clone(), on));
    if d.connected { c.button("Відʼєднати", link(false)); } else { c.button("Підключити", link(true)); }
    c.button("Видалити пристрій", Act::Link(LinkCmd::Unpair(d.id.clone())));
    c.note("Кнопки «Підключити» й «Відʼєднати» діють для звуку. Миша, клавіатура чи геймпад підключаються самі, коли їх увімкнути.", false);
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
pub fn track(i: &Item) -> (f32, f32) {
    // Без назви повзунок довший.
    let left = if matches!(i.body, Body::Slider { name: "", .. }) { 22.0 } else { 92.0 };
    (i.x + left, i.w - left - 62.0)
}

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
    Hw { ready: true, cpu: Some(0.38), gpu: Some(0.05), vram: Some(0.24), ram: Some(0.54), legion: true, admin: true, ac: true, battery: Some(80), left: Some(130), charge_limit: Some(true), sounds: [("Google Chrome", 70, false), ("Mercenary Kings", 35, false), ("Звуки Windows", 100, true)].into_iter().enumerate()
            .map(|(i, (n, volume, muted))| Sound { id: i as u32, name: n.into(), volume, muted }).collect(), charging: false, charge_info: String::new(),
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
            monitor: 3, vibration: 3, charge_wanted: None, virtual_on: true, gyro: &GYRO, asked: None, page: None, links: LINKS.get_or_init(crate::links::demo), typed: "", reveal: false, tiles: STD.get_or_init(some_tiles) }
    }

    static STD: std::sync::OnceLock<Vec<Quick>> = std::sync::OnceLock::new();

    fn some_tiles() -> Vec<Quick> {
        let mut t = Quick::standard();
        t.remove(3);
        t.push(Quick::own("", Action::keys(&["Ctrl", "C"])));
        t.push(Quick::own("Пошта", Action::Run { path: "https://mail.com".into(), args: String::new() }));
        t
    }

    #[test]
    fn every_program_has_its_own_volume() {
        let p = Power::default();
        let mut hw = demo();
        hw.assume(&Cmd::AppVolume(1, 50));
        hw.assume(&Cmd::AppMute(0, true));
        assert_eq!(hw.sounds.iter().map(|s| (s.volume, s.muted)).collect::<Vec<_>>(), [(70, true), (50, false), (100, true)]);
        let items = build(Tab::Quick, &View { page: Some(&Page::Mixer), ..view(&hw, &p) }).0;
        let sliders: Vec<_> = items.iter().filter(|i| matches!(i.body, Body::Slider { .. })).collect();
        assert_eq!(sliders.len(), 4);
        let (from, len) = track(sliders[2]);
        assert_eq!(slide_at(sliders[2], from + len), Some((Slide::App(1), 100)));
        // Збережена раніше кнопка теж веде сюди.
        assert!(crate::keys::READY.iter().any(|r| r.1 == MIXER));
    }

    #[test]
    fn charge_limit_keeps_the_choice_and_admits_doubt() {
        let p = Power::default();
        let show = |hw: &Hw, wanted| {
            let items = build(Tab::End, &View { charge_wanted: wanted, ..view(hw, &p) }).0;
            let next = items.iter().find_map(|i| match i.body { Body::Toggle { act: Act::Do(Cmd::ChargeLimit(n)), .. } => Some(n), _ => None }).unwrap();
            (!next, format!("{items:?}"))
        };
        let mut hw = Hw { charge_limit: Some(false), charge_info: "W0".into(), battery: Some(66), ..demo() };
        assert!(!show(&hw, None).0);
        let (on, text) = show(&hw, Some(true));
        assert!(on && text.contains("не підтвердила") && text.contains("W0"));
        (hw.charging, hw.battery) = (true, Some(90));
        assert!(show(&hw, Some(true)).1.contains("Ліміт не діє"));
        (hw.charging, hw.charge_limit) = (false, Some(true));
        assert!(!show(&hw, Some(true)).1.contains("Код"));
    }

    #[test]
    fn quick_buttons_can_be_edited() {
        let (hw, p) = (demo(), Power::default());
        let show = |page: &Page| build(Tab::Quick, &View { page: Some(page), ..view(&hw, &p) }).0;
        let acts = |page: &Page| show(page).into_iter().filter_map(|i| match i.body { Body::Tile { act, .. } | Body::Button { act, .. } => Some(act), _ => None }).collect::<Vec<_>>();
        assert!(acts(&Page::Tiles).contains(&Act::Page(Some(Page::Tile(15)))) && acts(&Page::Tiles).contains(&Act::TileReset));
        let add = acts(&Page::Add);
        assert!(add.contains(&Act::TileAdd(Quick::Std(Tile::Desktop))) && !add.contains(&Act::TileAdd(Quick::Std(Tile::Wifi))));
        assert!(acts(&Page::Keys(14)).contains(&Act::TileKey(14, "Shift")));
        assert!(acts(&Page::Tile(15)).contains(&Act::Page(Some(Page::Run(15)))));
        assert!(acts(&Page::Tile(0)).contains(&Act::TileMove(0, 0)) && acts(&Page::Tile(99)).len() == 1);
        let (items, _) = build(Tab::Quick, &view(&hw, &p));
        assert!(items.iter().any(|i| matches!(&i.body, Body::Tile { text, act: Act::Own(_), .. } if text == "Пошта")));
    }

    #[test]
    fn typed_address_opens_a_site_or_a_program() {
        for (a, b) in [("youtube.com", "https://youtube.com"), (" a.ua/x?q=1 ", "https://a.ua/x?q=1"), ("http://a.b", "http://a.b"),
            ("notepad.exe", "notepad.exe"), ("C:\\Games\\g.exe", "C:\\Games\\g.exe"), ("ms-settings:", "ms-settings:"), ("", ""), ("calc", "calc")] {
            assert_eq!(target(a), b);
        }
    }

    static LINKS: std::sync::OnceLock<Links> = std::sync::OnceLock::new();

    fn act_of(items: &[Item], name: &str) -> Act {
        items.iter().find_map(|i| match &i.body {
            Body::Link { text, act, .. } | Body::Button { text, act, .. } if text == name => Some(act.clone()),
            _ => None,
        }).unwrap_or_else(|| panic!("немає «{name}»"))
    }

    #[test]
    fn network_tap_does_the_obvious_thing() {
        let (hw, p) = (demo(), Power::default());
        let (items, _) = build(Tab::Quick, &View { page: Some(&Page::Nets), ..view(&hw, &p) });
        assert_eq!(act_of(&items, "Дім 5G"), Act::Page(Some(Page::Net("Дім 5G".into()))));
        assert_eq!(act_of(&items, "Телефон"), Act::Link(LinkCmd::Join("Телефон".into(), None)));
        assert_eq!(act_of(&items, "TP-Link_4F2A"), Act::Page(Some(Page::Key("TP-Link_4F2A".into()))));
        assert_eq!(act_of(&items, "Кавʼярня"), Act::Link(LinkCmd::Join("Кавʼярня".into(), None)));
        assert_eq!(act_of(&items, "Офіс"), Act::Settings(WIFI_SETTINGS));
        let off = Hw { wifi: Some(false), ..demo() };
        let (items, _) = build(Tab::Quick, &View { page: Some(&Page::Nets), ..view(&off, &p) });
        assert!(!items.iter().any(|i| matches!(i.body, Body::Link { .. })));
    }

    #[test]
    fn password_stays_hidden_until_asked() {
        let (hw, p) = (demo(), Power::default());
        let key = Page::Key("Телефон".into());
        let show = |reveal, typed| build(Tab::Quick, &View { page: Some(&key), typed, reveal, ..view(&hw, &p) }).0;
        assert!(!format!("{:?}", show(false, "secret-1")).contains("secret-1"));
        assert!(format!("{:?}", show(true, "secret-1")).contains("secret-1"));
        assert!(!show(false, "short").iter().any(|i| matches!(i.body, Body::Button { act: Act::Submit, .. })));
        assert_eq!(act_of(&show(false, "secret-1"), "Підключитися"), Act::Submit);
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
        let pages = [Page::Nets, Page::Net("Дім 5G".into()), Page::Key("Телефон".into()), Page::Devs, Page::Dev("Bluetooth#Bluetooth0-Миша".into()),
            Page::Mixer, Page::Tiles, Page::Add, Page::Tile(15), Page::Keys(14), Page::Run(15), Page::Name(15)];
        let prompt = Links { prompt: Some(Prompt::Enter), ..crate::links::demo() };
        let views = TABS.iter().map(|t| (t.0, None)).chain(pages.iter().map(|p| (Tab::Quick, Some(p))));
        for (t, page) in views {
            let (items, h) = build(t, &View { page, links: &prompt, ..view(&hw, &p) });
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
