//! Пресети й налаштування: усе, що зберігається у файлі.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[repr(u8)]
pub enum Btn {
    A, B, X, Y, LB, RB, LT, RT, L3, R3, Up, Down, Left, Right, View, Menu,
    LegionL, LegionR, Y1, Y2,
    /// Кнопка Xbox. Фізично її немає, але віртуальний геймпад уміє її натискати.
    Guide,
}

impl Btn {
    pub const COUNT: usize = 21;
    pub const PHYSICAL: [Btn; 20] = [
        Btn::A, Btn::B, Btn::X, Btn::Y, Btn::LB, Btn::RB, Btn::LT, Btn::RT, Btn::L3, Btn::R3,
        Btn::Up, Btn::Down, Btn::Left, Btn::Right, Btn::View, Btn::Menu,
        Btn::LegionL, Btn::LegionR, Btn::Y1, Btn::Y2,
    ];

    pub fn bit(self) -> u32 {
        1 << self as u32
    }

    /// Цих кнопок немає у звичайному геймпаді Xbox, тож гра їх не бачить.
    pub fn is_extra(self) -> bool {
        matches!(self, Btn::LegionL | Btn::LegionR | Btn::Y1 | Btn::Y2)
    }

    pub fn label(self) -> &'static str {
        match self {
            Btn::A => "A", Btn::B => "B", Btn::X => "X", Btn::Y => "Y",
            Btn::LB => "LB", Btn::RB => "RB", Btn::LT => "LT", Btn::RT => "RT",
            Btn::L3 => "Лівий стік", Btn::R3 => "Правий стік",
            Btn::Up => "Хрест вгору", Btn::Down => "Хрест вниз",
            Btn::Left => "Хрест вліво", Btn::Right => "Хрест вправо",
            Btn::View => "View", Btn::Menu => "Menu",
            Btn::LegionL => "Legion L", Btn::LegionR => "Legion R",
            Btn::Y1 => "Y1 (ззаду)", Btn::Y2 => "Y2 (ззаду)",
            Btn::Guide => "Xbox",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mouse { Left, Right, Middle, Back, Forward, WheelUp, WheelDown }

impl Mouse {
    pub const ALL: [Mouse; 7] = [Mouse::Left, Mouse::Right, Mouse::Middle, Mouse::Back,
        Mouse::Forward, Mouse::WheelUp, Mouse::WheelDown];

    pub fn label(self) -> &'static str {
        match self {
            Mouse::Left => "Ліва кнопка миші", Mouse::Right => "Права кнопка миші",
            Mouse::Middle => "Середня кнопка миші", Mouse::Back => "Миша: назад",
            Mouse::Forward => "Миша: вперед", Mouse::WheelUp => "Коліщатко вгору",
            Mouse::WheelDown => "Коліщатко вниз",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Action {
    #[default]
    Default,
    Off,
    Pad(Btn),
    /// Назви клавіш із таблиці `keys`; тримаються всі разом.
    Keys(Vec<String>),
    Mouse(Mouse),
    Run { path: String, args: String },
    /// Пресет за назвою.
    Preset(String),
    NextPreset,
    /// Показати або сховати GoPad.
    ShowApp,
    /// Показати або сховати екранну клавіатуру.
    Keyboard,
    /// Показати або сховати Пульт (панель праворуч).
    Panel,
}

impl Action {
    pub fn keys(names: &[&str]) -> Action {
        Action::Keys(names.iter().map(|s| s.to_string()).collect())
    }

    pub fn label(&self) -> String {
        match self {
            Action::Default => "Без змін".into(),
            Action::Off => "Вимкнено".into(),
            Action::Pad(b) => format!("Геймпад: {}", b.label()),
            Action::Keys(k) if k.is_empty() => "Клавіші не вибрано".into(),
            Action::Keys(k) => k.join(" + "),
            Action::Mouse(m) => m.label().into(),
            Action::Run { path, .. } if path.is_empty() => "Команду не вибрано".into(),
            Action::Run { path, .. } => {
                let name = path.trim_end_matches(['\\', '/']).rsplit(['\\', '/']).next().unwrap_or(path);
                format!("Запустити {name}")
            }
            Action::Preset(p) => format!("Пресет «{p}»"),
            Action::NextPreset => "Наступний пресет".into(),
            Action::ShowApp => "Відкрити / сховати GoPad".into(),
            Action::Keyboard => "Екранна клавіатура".into(),
            Action::Panel => "Пульт".into(),
        }
    }

    /// Разова дія: спрацьовує один раз, а не тримається разом із кнопкою.
    pub fn is_one_shot(&self) -> bool {
        matches!(self, Action::Run { .. } | Action::Preset(_) | Action::NextPreset | Action::ShowApp | Action::Keyboard | Action::Panel)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum StickMode { Pad, Mouse, Scroll, Keys, Off }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stick {
    pub mode: StickMode,
    /// 1…100, для миші та прокручування.
    pub speed: f32,
    /// Мертва зона, 0…0.5.
    pub deadzone: f32,
    /// Інверсія: міняє місцями вгору й вниз або вліво й вправо.
    pub flip_y: bool,
    pub flip_x: bool,
    /// Дії для вгору, вниз, вліво, вправо в режимі `Keys`.
    pub dirs: [Action; 4],
}

impl Default for Stick {
    fn default() -> Self {
        Stick {
            mode: StickMode::Pad,
            speed: 40.0,
            deadzone: 0.12,
            flip_y: false,
            flip_x: false,
            dirs: ["W", "S", "A", "D"].map(|k| Action::keys(&[k])),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Combo {
    pub buttons: Vec<Btn>,
    pub action: Action,
}

impl Combo {
    pub fn mask(&self) -> u32 {
        self.buttons.iter().fold(0, |m, b| m | b.bit())
    }

    pub fn buttons_label(&self) -> String {
        if self.buttons.is_empty() { return "Кнопки не вибрано".into(); }
        self.buttons.iter().map(|b| b.label()).collect::<Vec<_>>().join(" + ")
    }
}

/// Збіг двох комбінацій із різними діями.
#[derive(Clone, Debug, PartialEq)]
pub struct Clash {
    mask: u32,
    /// Ті самі кнопки; інакше одна комбінація – частина іншої.
    pub same: bool,
    pub buttons: String,
    pub action: Action,
    /// Порожньо – комбінація спільна.
    pub presets: Vec<String>,
}

impl Clash {
    pub fn text(&self) -> String {
        let place = match &self.presets[..] {
            [] => "спільна".to_string(),
            [one] => format!("пресет «{one}»"),
            many => format!("пресети «{}»", many.join("», «")),
        };
        let action = self.action.label();
        if self.same { format!("Увага: ці кнопки вже виконують «{action}» ({place}). Спрацюють обидві дії") }
        else { format!("Увага: перетинається з {} – «{action}» ({place}). Можуть спрацювати обидві дії", self.buttons) }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum GyroMode { #[default] Off, Mouse, Stick }

/// Нахил приставки керує прицілом.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Gyro {
    pub mode: GyroMode,
    pub speed: u32,
    /// Працює, лише поки натиснуто цю кнопку. None – завжди.
    pub hold: Option<Btn>,
    pub flip_x: bool,
    pub flip_y: bool,
}

impl Default for Gyro {
    fn default() -> Self { Gyro { mode: GyroMode::Off, speed: 50, hold: None, flip_x: false, flip_y: false } }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preset {
    pub name: String,
    /// Файли ігор (малими літерами), для яких пресет вмикається сам.
    pub games: Vec<String>,
    pub map: BTreeMap<Btn, Action>,
    pub combos: Vec<Combo>,
    pub left: Stick,
    pub right: Stick,
    pub gyro: Gyro,
    /// Своя потужність; без неї діє загальна.
    pub power: Option<crate::panel::Power>,
}

impl Preset {
    pub fn action(&self, b: Btn) -> &Action {
        self.map.get(&b).unwrap_or(&Action::Default)
    }

    /// Прибирає стрілки з хрестовини: для вікон, які й самі її слухають, щоб крок не подвоювався.
    pub fn without_arrows(&mut self) {
        for (b, k) in [(Btn::Up, "Вгору"), (Btn::Down, "Вниз"), (Btn::Left, "Вліво"), (Btn::Right, "Вправо")] {
            if self.map.get(&b) == Some(&Action::keys(&[k])) { self.map.insert(b, Action::Off); }
        }
    }

    /// Чи потрібен віртуальний геймпад, щоб пресет працював повністю.
    pub fn needs_pad(&self) -> bool {
        let pad = |a: &Action| matches!(a, Action::Pad(_));
        self.map.iter().any(|(b, a)| pad(a) || (!b.is_extra() && *a != Action::Default))
            || self.combos.iter().any(|c| pad(&c.action))
            || self.gyro.mode == GyroMode::Stick
            || [&self.left, &self.right].iter().any(|s| s.mode != StickMode::Pad)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub presets: Vec<Preset>,
    pub active: usize,
    /// Комбінації, що діють у кожному пресеті.
    pub shared: Vec<Combo>,
    pub enabled: bool,
    pub auto_switch: bool,
    /// Повна заміна геймпада через ViGEmBus і HidHide.
    pub virtual_pad: bool,
    /// Разом із повною заміною ховати справжній геймпад (HidHide).
    pub hide_pad: bool,
    /// Не слати стрілки з хрестовини туди, де її вже розуміє сама Windows.
    pub arrows_once: bool,
    /// Не давати Legion Space відкриватися кнопками Legion.
    pub block_legion_space: bool,
    /// Тип запуску служби Lenovo до вимкнення, щоб повернути як було.
    pub legion_service_start: Option<u32>,
    /// Режим, вати й вентилятор, вибрані в Пульті.
    pub power: crate::panel::Power,
    /// Рядок із кадрами поверх гри: 0 – немає, 1 – лише кадри, 2 – основне, 3 – усе.
    pub monitor: u8,
    /// Сила вібрації з повною заміною: 0 – немає, 3 – повна.
    pub vibration: u8,
    /// Кнопки швидкого доступу в Пульті.
    pub tiles: Vec<crate::panel::Quick>,
    pub zoom: f32,
    /// Версія стандартних призначень; у файлах першого випуску поля немає.
    #[serde(default)]
    pub version: u32,
}

const VERSION: u32 = 3;

/// Кожна версія налаштувань має свій файл, тож стару програму можна запустити знову.
fn file_name(version: u32) -> String {
    if version < 2 { "config.json".into() } else { format!("config-{version}.json") }
}

impl Default for Config {
    fn default() -> Self {
        Config {
            presets: default_presets(), active: 0, shared: vec![], enabled: true, auto_switch: true,
            virtual_pad: false, hide_pad: true, arrows_once: true, block_legion_space: false, legion_service_start: None,
            power: Default::default(), monitor: 0, vibration: 3, tiles: crate::panel::Quick::standard(), zoom: 1.0, version: VERSION,
        }
    }
}

impl Config {
    pub fn dir() -> PathBuf {
        let base = std::env::var_os("APPDATA").or_else(|| std::env::var_os("XDG_CONFIG_HOME"))
            .map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
        base.join("GoPad")
    }

    /// Бере найновіший зрозумілий файл; старіші лишаються для старих версій програми.
    pub fn load() -> Config {
        let c = Self::load_from(&Self::dir());
        if !Self::dir().join(file_name(VERSION)).exists() { let _ = c.save(); }
        c
    }

    fn load_from(dir: &Path) -> Config {
        for v in (0..=VERSION).rev() {
            let path = dir.join(file_name(v));
            let Ok(text) = std::fs::read_to_string(&path) else { continue };
            match serde_json::from_str::<Config>(&text) {
                Ok(mut c) => {
                    c.repair();
                    c.migrate();
                    return c;
                }
                // Не затираємо зіпсований файл: у ньому можуть бути пресети користувача.
                Err(_) if v == VERSION => { let _ = std::fs::rename(&path, path.with_extension("broken.json")); }
                Err(_) => {}
            }
        }
        Config::default()
    }

    pub fn repair(&mut self) {
        if self.presets.is_empty() { self.presets = default_presets(); }
        self.active = self.active.min(self.presets.len() - 1);
        for p in &mut self.presets { p.gyro.speed = p.gyro.speed.clamp(1, 100); }
        self.zoom = if self.zoom.is_finite() { self.zoom.clamp(0.7, 1.8) } else { 1.0 };
    }

    /// Версія 1: GoPad відкриває View, а не Legion L. Версія 2: Legion R – клавіатура GoPad замість
    /// клавіатури Windows. Версія 3: Legion R – Пульт, а клавіатура переїхала на вільну Legion L. Власні призначення людини не чіпаємо.
    fn migrate(&mut self) -> bool {
        if self.version >= VERSION { return false; }
        for p in &mut self.presets {
            if *p.action(Btn::LegionR) == Action::keys(&["Win", "Ctrl", "O"]) { p.map.insert(Btn::LegionR, Action::Keyboard); }
            if self.version == 0 && *p.action(Btn::LegionL) == Action::ShowApp { p.map.insert(Btn::LegionL, Action::Off); }
            if *p.action(Btn::LegionR) == Action::Keyboard {
                p.map.insert(Btn::LegionR, Action::Panel);
                if *p.action(Btn::LegionL) == Action::Off { p.map.insert(Btn::LegionL, Action::Keyboard); }
            }
            if self.version >= 1 { continue; }
            let old = [Action::Default, Action::keys(&["Alt", "Tab"]), Action::keys(&["Tab"])];
            if old.contains(p.action(Btn::View)) { p.map.insert(Btn::View, Action::ShowApp); }
        }
        self.version = VERSION;
        true
    }

    pub fn save(&self) -> std::io::Result<()> {
        let path = Self::dir().join(file_name(VERSION));
        std::fs::create_dir_all(path.parent().unwrap())?;
        // Через тимчасовий файл, щоб вимкнення живлення не зіпсувало пресети.
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, serde_json::to_string_pretty(self)?)?;
        std::fs::rename(tmp, path)
    }

    pub fn free_name(&self, base: &str) -> String {
        let taken = |n: &str| self.presets.iter().any(|p| p.name == n);
        if !taken(base) { return base.into(); }
        (2..).map(|i| format!("{base} {i}")).find(|n| !taken(n)).unwrap()
    }

    /// Змінює назву разом із діями, які на неї посилаються.
    pub fn rename(&mut self, index: usize, name: &str) {
        let old = std::mem::replace(&mut self.presets[index].name, name.into());
        for p in &mut self.presets {
            let actions = p.map.values_mut().chain(p.combos.iter_mut().map(|c| &mut c.action))
                .chain(p.left.dirs.iter_mut()).chain(p.right.dirs.iter_mut());
            for a in actions {
                if *a == Action::Preset(old.clone()) { *a = Action::Preset(name.into()); }
            }
        }
        let tiles = self.tiles.iter_mut().filter_map(|t| match t { crate::panel::Quick::Own { action, .. } => Some(action), _ => None });
        for a in self.shared.iter_mut().map(|c| &mut c.action).chain(tiles) {
            if *a == Action::Preset(old.clone()) { *a = Action::Preset(name.into()); }
        }
    }

    // Номер комбінації наскрізний: спершу власні комбінації активного пресета, далі спільні.

    fn own(&self) -> usize { self.presets[self.active].combos.len() }

    pub fn combo_count(&self) -> usize { self.own() + self.shared.len() }

    pub fn is_shared(&self, i: usize) -> bool { i >= self.own() }

    pub fn combo(&self, i: usize) -> Option<&Combo> {
        self.presets[self.active].combos.iter().chain(&self.shared).nth(i)
    }

    pub fn combo_mut(&mut self, i: usize) -> Option<&mut Combo> {
        self.presets[self.active].combos.iter_mut().chain(&mut self.shared).nth(i)
    }

    pub fn remove_combo(&mut self, i: usize) -> Combo {
        let own = self.own();
        if i < own { self.presets[self.active].combos.remove(i) } else { self.shared.remove(i - own) }
    }

    /// Робить комбінацію спільною або повертає в активний пресет. Віддає її новий номер.
    pub fn toggle_shared(&mut self, i: usize) -> usize {
        let was = self.is_shared(i);
        let c = self.remove_combo(i);
        if was {
            self.presets[self.active].combos.push(c);
            self.own() - 1
        } else {
            self.shared.push(c);
            self.combo_count() - 1
        }
    }

    /// Потужність, яка має діяти зараз: пресета або загальна.
    pub fn power_now(&self) -> &crate::panel::Power {
        self.presets[self.active].power.as_ref().unwrap_or(&self.power)
    }

    pub fn power_mut(&mut self) -> &mut crate::panel::Power {
        self.presets[self.active].power.as_mut().unwrap_or(&mut self.power)
    }

    /// Активний пресет отримує власну потужність (спершу таку, як зараз) або повертається до загальної.
    pub fn split_power(&mut self, own: bool) {
        // Загальна теж має бути відома, інакше після гри не було б до чого повертатися.
        self.power.managed = true;
        self.presets[self.active].power = own.then(|| self.power.clone());
    }

    /// Активний пресет разом зі спільними комбінаціями. Однакові діють один раз.
    pub fn current(&self) -> Preset {
        let mut p = self.presets[self.active].clone();
        for c in &self.shared {
            if !p.combos.iter().any(|o| o.mask() == c.mask() && o.action == c.action) { p.combos.push(c.clone()); }
        }
        p
    }

    /// Комбінації, які можуть спрацювати разом із цією та зробити щось інше.
    /// Спільну порівнюємо з усіма пресетами, власну – зі своїм і спільними.
    pub fn clashes(&self, i: usize) -> Vec<Clash> {
        let Some(me) = self.combo(i) else { return vec![] };
        let (m, shared) = (me.mask(), self.is_shared(i));
        let mut out: Vec<Clash> = vec![];
        if m.count_ones() < 2 { return out; }
        let presets = self.presets.iter().enumerate().filter(|(n, _)| shared || *n == self.active)
            .flat_map(|(_, p)| p.combos.iter().map(move |c| (c, Some(&p.name))));
        for (c, place) in presets.chain(self.shared.iter().map(|c| (c, None))) {
            let o = c.mask();
            let overlap = o.count_ones() >= 2 && (o & m == m || o & m == o);
            if std::ptr::eq(c, me) || !overlap || c.action == me.action { continue; }
            match out.iter_mut().find(|x| x.mask == o && x.action == c.action) {
                Some(x) => x.presets.extend(place.filter(|n| !x.presets.contains(n)).cloned()),
                None => out.push(Clash { mask: o, same: o == m, buttons: c.buttons_label(), action: c.action.clone(),
                    presets: place.cloned().into_iter().collect() }),
            }
        }
        out
    }
}

/// Основа кожного нового пресета.
pub fn common(name: &str) -> Preset {
    let mut p = Preset { name: name.into(), ..Default::default() };
    p.map.insert(Btn::View, Action::ShowApp);
    p.map.insert(Btn::LegionL, Action::Keyboard);
    p.map.insert(Btn::LegionR, Action::Panel);
    p.combos = vec![
        Combo { buttons: vec![Btn::LegionL, Btn::X], action: Action::keys(&["Win", "PrtSc"]) },
        Combo { buttons: vec![Btn::LegionL, Btn::Y], action: Action::keys(&["Ctrl", "Shift", "Esc"]) },
        Combo { buttons: vec![Btn::LegionL, Btn::RB], action: Action::NextPreset },
    ];
    p
}

pub fn default_presets() -> Vec<Preset> {
    use Btn::*;
    let pad = common("Геймпад");

    let mut desk = common("Робочий стіл");
    desk.right.mode = StickMode::Mouse;
    desk.left.mode = StickMode::Scroll;
    for (b, a) in [
        (RT, Action::Mouse(Mouse::Left)), (LT, Action::Mouse(Mouse::Right)),
        (R3, Action::Mouse(Mouse::Middle)),
        (A, Action::keys(&["Enter"])), (B, Action::keys(&["Esc"])),
        (X, Action::keys(&["Backspace"])), (Y, Action::keys(&["Space"])),
        (LB, Action::Mouse(Mouse::Back)), (RB, Action::Mouse(Mouse::Forward)),
        (Up, Action::keys(&["Вгору"])), (Down, Action::keys(&["Вниз"])),
        (Left, Action::keys(&["Вліво"])), (Right, Action::keys(&["Вправо"])),
        (Menu, Action::keys(&["Win"])),
        (Y1, Action::keys(&["Ctrl", "C"])), (Y2, Action::keys(&["Ctrl", "V"])),
    ] { desk.map.insert(b, a); }

    let mut kbm = common("Клавіатура й миша");
    kbm.left.mode = StickMode::Keys;
    kbm.right.mode = StickMode::Mouse;
    for (b, k) in [
        (A, "Space"), (B, "Ctrl"), (X, "R"), (Y, "E"), (LB, "Q"), (RB, "F"), (L3, "Shift"),
        (R3, "V"), (Up, "1"), (Right, "2"), (Down, "3"), (Left, "4"),
        (Menu, "Esc"), (Y1, "C"), (Y2, "G"),
    ] { kbm.map.insert(b, Action::keys(&[k])); }
    kbm.map.insert(RT, Action::Mouse(Mouse::Left));
    kbm.map.insert(LT, Action::Mouse(Mouse::Right));
    vec![pad, desk, kbm]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_combos_work_everywhere_and_report_clashes() {
        let mut c = Config::default();
        let own = c.combo_count();
        assert!((0..own).all(|i| c.clashes(i).is_empty() && !c.is_shared(i)));

        // Однакова в усіх пресетах: діє один раз і без попередження.
        let i = c.toggle_shared(2);
        assert_eq!((i, c.is_shared(i), c.combo_count()), (own - 1, true, own));
        assert!(c.clashes(i).is_empty());
        for a in 0..c.presets.len() {
            c.active = a;
            assert_eq!(c.current().combos.iter().filter(|x| x.action == Action::NextPreset).count(), 1);
        }

        // Інша дія на тих самих кнопках: заважає двом пресетам, де лишилася стара.
        c.active = 0;
        let i = c.combo_count() - 1;
        c.combo_mut(i).unwrap().action = Action::Panel;
        let v = c.clashes(i);
        assert_eq!((v.len(), v[0].same, v[0].presets.len()), (1, true, 2));
        c.active = 1;
        let v = c.clashes(2);
        assert_eq!((v.len(), v[0].same, v[0].presets.len()), (1, true, 0));

        // Довша комбінація містить коротшу.
        c.active = 0;
        c.presets[0].combos.push(Combo { buttons: vec![Btn::LegionL, Btn::RB, Btn::A], action: Action::Keyboard });
        let v = c.clashes(2);
        assert_eq!((v.len(), v[0].same, v[0].action.clone()), (1, false, Action::Panel));

        // Дві однакові комбінації в одному пресеті: його назва лише раз.
        let twin = c.presets[0].combos[2].clone();
        c.presets[0].combos.push(twin);
        assert_eq!(c.clashes(c.combo_count() - 1)[0].presets.len(), 1);

        let i = c.toggle_shared(c.combo_count() - 1);
        assert!(!c.is_shared(i) && c.shared.is_empty());
    }

    #[test]
    fn preset_power_does_not_touch_the_common_one() {
        let mut c = Config::default();
        c.split_power(true);
        c.power_mut().mode = crate::panel::PERFORMANCE;
        assert_eq!((c.power_now().mode, c.power.mode), (crate::panel::PERFORMANCE, crate::panel::BALANCED));
        assert!(c.power_now().managed && c.power.managed);
        let back: Config = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
        assert!(back == c);
        c.active = 1;
        assert_eq!(c.power_now().mode, crate::panel::BALANCED);
        c.power_mut().mode = crate::panel::QUIET;
        c.active = 0;
        assert_eq!(c.power_now().mode, crate::panel::PERFORMANCE);
        c.split_power(false);
        assert_eq!(c.power_now().mode, crate::panel::QUIET);
    }

    #[test]
    fn only_plain_dpad_arrows_are_left_to_windows() {
        let mut p = default_presets().remove(1);
        p.map.insert(Btn::Left, Action::keys(&["Alt", "Вліво"]));
        let before = p.clone();
        p.without_arrows();
        for b in [Btn::Up, Btn::Down, Btn::Right] { assert_eq!(p.action(b), &Action::Off); }
        for b in [Btn::Left, Btn::A, Btn::B] { assert_eq!(p.action(b), before.action(b)); }
    }

    #[test]
    fn config_survives_json_and_all_default_keys_exist() {
        let c = Config::default();
        let back: Config = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
        assert_eq!(c, back);
        for p in &c.presets {
            let all = p.map.values().chain(p.combos.iter().map(|c| &c.action))
                .chain(&p.left.dirs).chain(&p.right.dirs);
            for a in all {
                if let Action::Keys(k) = a {
                    for name in k { assert!(crate::keys::find(name).is_some(), "{name}"); }
                }
            }
        }
    }

    #[test]
    fn repair_fixes_bad_values() {
        let mut c: Config = serde_json::from_str(r#"{"presets":[],"active":9,"zoom":50}"#).unwrap();
        c.repair();
        assert_eq!((c.presets.len(), c.active), (3, 2));
        assert_eq!(c.zoom, 1.8);
    }

    #[test]
    fn old_file_gets_new_view_button_but_keeps_own_choices() {
        let mut c: Config = serde_json::from_str(r#"{"presets":[
            {"name":"a","map":{"LegionL":"ShowApp","View":{"Keys":["Tab"]}}},
            {"name":"b","map":{"LegionL":{"Keys":["Q"]},"View":{"Keys":["M"]}}},
            {"name":"c"}]}"#).unwrap();
        assert!(c.migrate() && !c.migrate());
        let get = |i: usize, b| c.presets[i].action(b).clone();
        assert_eq!((get(0, Btn::LegionL), get(0, Btn::View)), (Action::Off, Action::ShowApp));
        assert_eq!((get(1, Btn::LegionL), get(1, Btn::View)), (Action::keys(&["Q"]), Action::keys(&["M"])));
        assert_eq!(get(2, Btn::View), Action::ShowApp);
        for p in default_presets() {
            assert_eq!((p.action(Btn::View), p.action(Btn::LegionL)), (&Action::ShowApp, &Action::Keyboard));
        }
    }

    #[test]
    fn version_1_gets_panel_but_view_stays_as_set() {
        let mut c: Config = serde_json::from_str(r#"{"version":1,"presets":[
            {"name":"a","map":{"LegionR":{"Keys":["Win","Ctrl","O"]}}},
            {"name":"b","map":{"LegionR":"Off","View":{"Keys":["Tab"]}}}]}"#).unwrap();
        assert!(c.migrate());
        assert_eq!(*c.presets[0].action(Btn::LegionR), Action::Panel);
        assert_eq!(*c.presets[0].action(Btn::LegionL), Action::Default); // не чіпали – отже, вибір людини
        assert_eq!(*c.presets[0].action(Btn::View), Action::Default);
        assert_eq!(*c.presets[1].action(Btn::LegionR), Action::Off);
        assert_eq!(*c.presets[1].action(Btn::View), Action::keys(&["Tab"]));
    }

    #[test]
    fn old_and_new_programs_keep_separate_files() {
        let dir = std::env::temp_dir().join(format!("gopad-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let old = r#"{"version":1,"presets":[{"name":"Мій"}]}"#;
        std::fs::write(dir.join("config.json"), old).unwrap();
        assert_eq!(Config::load_from(&dir).presets[0].name, "Мій");
        std::fs::write(dir.join("config-3.json"), r#"{"version":3,"presets":[{"name":"Новий"}]}"#).unwrap();
        assert_eq!(Config::load_from(&dir).presets[0].name, "Новий");
        // Зіпсований новий файл: беремо старий, а зіпсований зберігаємо.
        std::fs::write(dir.join("config-3.json"), "{").unwrap();
        assert_eq!(Config::load_from(&dir).presets[0].name, "Мій");
        assert!(dir.join("config-3.broken.json").exists());
        assert_eq!(std::fs::read_to_string(dir.join("config.json")).unwrap(), old);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn version_2_moves_keyboard_to_free_legion_l() {
        let mut c: Config = serde_json::from_str(r#"{"version":2,"presets":[
            {"name":"a","map":{"LegionL":"Off","LegionR":"Keyboard"}},
            {"name":"b","map":{"LegionL":{"Keys":["Q"]},"LegionR":"Keyboard"}},
            {"name":"c","map":{"LegionL":"Off","LegionR":{"Keys":["E"]}}}]}"#).unwrap();
        assert!(c.migrate() && !c.migrate());
        let get = |i: usize| (c.presets[i].action(Btn::LegionL).clone(), c.presets[i].action(Btn::LegionR).clone());
        assert_eq!(get(0), (Action::Keyboard, Action::Panel));
        assert_eq!(get(1), (Action::keys(&["Q"]), Action::Panel));
        assert_eq!(get(2), (Action::Off, Action::keys(&["E"])));
    }

    #[test]
    fn rename_updates_links() {
        let mut c = Config::default();
        c.presets[0].map.insert(Btn::Y1, Action::Preset("Робочий стіл".into()));
        c.rename(1, "ПК");
        assert_eq!(*c.presets[0].action(Btn::Y1), Action::Preset("ПК".into()));
        assert_eq!(c.free_name("ПК"), "ПК 2");
    }
}
