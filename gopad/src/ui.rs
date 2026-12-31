//! Екран, розрахований на палець: великі цілі й мінімум введення тексту.

use crate::engine::Input;
use crate::keys;
use crate::model::*;
use crate::platform::{self, Drivers};
use crate::runtime::{Live, Shared};
use eframe::egui::{self, vec2, Align, Align2, Color32, FontId, Layout, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

const BG: Color32 = Color32::from_rgb(0x14, 0x18, 0x1E);
const CARD: Color32 = Color32::from_rgb(0x20, 0x27, 0x30);
const RAISED: Color32 = Color32::from_rgb(0x32, 0x3C, 0x48);
const TEXT: Color32 = Color32::from_rgb(0xF0, 0xF3, 0xF6);
const MUTED: Color32 = Color32::from_rgb(0xA4, 0xB0, 0xBC);
const ACCENT: Color32 = Color32::from_rgb(0xFF, 0x9D, 0x4D);
const ON_ACCENT: Color32 = Color32::from_rgb(0x2B, 0x15, 0x02);
const GOOD: Color32 = Color32::from_rgb(0x72, 0xD3, 0x8F);
const BAD: Color32 = Color32::from_rgb(0xFF, 0x8B, 0x7B);

const TOUCH: f32 = 46.0;
const GAP: f32 = 8.0;

const VIGEM_URL: &str = "https://github.com/nefarius/ViGEmBus/releases/latest";
const HIDHIDE_URL: &str = "https://github.com/nefarius/HidHide/releases/latest";

#[derive(Clone, Copy, PartialEq)]
enum Tab { Buttons, Combos, Sticks, Preset, Settings }

/// Що саме редагується на екрані вибору дії.
#[derive(Clone, Copy, PartialEq)]
enum Target { Button(Btn), Combo(usize), Dir(bool, usize) }

#[derive(Clone, Copy, PartialEq)]
enum Page { Main, Action(Target), Combo(usize) }

#[derive(Clone, Copy, PartialEq)]
enum Kind { Default, Off, Pad, Keys, Mouse, Run, App }

pub struct App {
    shared: Arc<Shared>,
    tab: Tab,
    page: Page,
    kind: Kind,
    captured: u32,
    drivers: Drivers,
    autostart: bool,
    apps: Vec<String>,
    note: Option<String>,
    confirm_delete: bool,
    hide_frames: u8,
}

impl App {
    pub fn new(cc: &eframe::CreationContext, shared: Arc<Shared>, hidden: bool) -> App {
        style(&cc.egui_ctx);
        let mut app = App {
            shared, tab: Tab::Buttons, page: Page::Main, kind: Kind::Default, captured: 0,
            drivers: platform::drivers(), autostart: platform::autostart(), apps: vec![], note: None,
            confirm_delete: false, hide_frames: if hidden { 3 } else { 0 },
        };
        #[cfg(debug_assertions)]
        app.open_for_screenshot();
        #[cfg(not(debug_assertions))]
        let _ = &mut app;
        app
    }

    /// Лише для знімків екрана під час розробки: GOPAD_PAGE=keys тощо.
    #[cfg(debug_assertions)]
    fn open_for_screenshot(&mut self) {
        let Ok(p) = std::env::var("GOPAD_PAGE") else { return };
        match p.as_str() {
            "combos" => self.tab = Tab::Combos,
            "sticks" => self.tab = Tab::Sticks,
            "preset" => self.open_tab(Tab::Preset),
            "settings" => self.tab = Tab::Settings,
            "clash" => {
                self.tab = Tab::Combos;
                let mut c = self.shared.config.lock().unwrap();
                let i = c.toggle_shared(2);
                c.combo_mut(i).unwrap().action = Action::Panel;
                c.presets[0].combos.push(Combo { buttons: vec![Btn::LegionL, Btn::RB, Btn::A], action: Action::Keyboard });
            }
            "combo" => self.page = Page::Combo(0),
            "keys" => { self.page = Page::Action(Target::Button(Btn::LegionR)); self.kind = Kind::Keys }
            "run" => { self.page = Page::Action(Target::Button(Btn::Y1)); self.kind = Kind::Run }
            "pad" => { self.page = Page::Action(Target::Button(Btn::A)); self.kind = Kind::Pad }
            _ => {}
        }
    }

    fn open_tab(&mut self, tab: Tab) {
        self.tab = tab;
        self.note = None;
        self.confirm_delete = false;
        match tab {
            Tab::Preset => self.apps = platform::running_apps(),
            Tab::Settings => self.drivers = platform::drivers(),
            _ => {}
        }
    }

    fn edit(&mut self, target: Target, action: &Action) {
        self.kind = match action {
            Action::Default => Kind::Default,
            Action::Off => Kind::Off,
            Action::Pad(_) => Kind::Pad,
            Action::Keys(_) => Kind::Keys,
            Action::Mouse(_) => Kind::Mouse,
            Action::Run { .. } => Kind::Run,
            _ => Kind::App,
        };
        // Для кнопки «без змін» одразу показуємо найпотрібніше – клавіатуру.
        if self.kind == Kind::Default { self.kind = Kind::Keys; }
        self.note = None;
        self.page = Page::Action(target);
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if ctx.input(|i| i.viewport().close_requested()) && cfg!(windows) {
            // Хрестик ховає програму в трей: перепризначення працює далі.
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.page = Page::Main;
            self.shared.capture.store(false, Ordering::SeqCst);
            platform::hide_window();
        }
        if self.hide_frames > 0 {
            self.hide_frames -= 1;
            platform::hide_window();
            ctx.request_repaint();
        }

        let before = self.shared.config.lock().unwrap().clone();
        let mut c = before.clone();
        let live = self.shared.live.lock().unwrap().clone();
        if ctx.zoom_factor() != c.zoom && !ctx.input(|i| i.pointer.any_down()) { ctx.set_zoom_factor(c.zoom); }

        let full = ui.max_rect();
        ui.painter().rect_filled(full, 0.0, BG);
        let area = full.shrink(12.0);
        match self.page {
            Page::Main => {
                let side = Rect::from_min_size(area.min, vec2(190.0, area.height()));
                let main = Rect::from_min_max(Pos2::new(side.right() + 14.0, area.top()), area.max);
                within(ui, side, "side", |ui| self.sidebar(ui, &mut c, &live));
                within(ui, main, "main", |ui| self.main(ui, &mut c, &live));
            }
            Page::Action(t) => within(ui, area, "action", |ui| self.action_page(ui, &mut c, t)),
            Page::Combo(i) => within(ui, area, "combo", |ui| self.combo_page(ui, &mut c, i, &live)),
        }
        let capture = matches!(self.page, Page::Combo(_));
        self.shared.capture.store(capture, Ordering::SeqCst);

        if c != before {
            let mut s = self.shared.config.lock().unwrap();
            // Гра могла тим часом змінити активний пресет – не відкочуємо.
            if c.active == before.active && s.active < c.presets.len() && c.presets.len() == before.presets.len() {
                c.active = s.active;
            }
            (c.power, c.monitor, c.vibration) = (s.power.clone(), s.monitor, s.vibration); // їх змінює лише праве меню
            *s = c;
        }
        ctx.request_repaint_after(Duration::from_millis(if ctx.input(|i| i.focused) { 40 } else { 500 }));
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        crate::runtime::shutdown();
        platform::restore_pad();
    }
}

impl App {
    // ---------- бічна панель ----------

    fn sidebar(&mut self, ui: &mut Ui, c: &mut Config, live: &Live) {
        let w = ui.available_width();
        let (text, fill, color) = if c.enabled { ("Увімкнено", ACCENT, ON_ACCENT) } else { ("Вимкнено", RAISED, TEXT) };
        if big(ui, vec2(w, 54.0), text, fill, color, 19.0).clicked() { c.enabled = !c.enabled; }
        let (state, color) = match (live.save_error.as_ref().or(live.error.as_ref()), live.connected) {
            (Some(e), _) => (e.as_str(), BAD),
            (None, false) => ("Геймпад не знайдено", BAD),
            (None, true) if live.virtual_on => ("Повна заміна працює", GOOD),
            (None, true) => ("Геймпад підключено", GOOD),
        };
        ui.label(RichText::new(state).size(13.5).color(color));
        ui.add_space(6.0);
        heading(ui, "Пресети");
        let list_h = (ui.available_height() - (TOUCH + GAP) * 2.0 - 24.0).max(TOUCH);
        egui::ScrollArea::vertical().id_salt("presets").max_height(list_h).auto_shrink([false, true]).show(ui, |ui| {
            for i in 0..c.presets.len() {
                let on = i == c.active;
                if choice(ui, vec2(w, 50.0), &c.presets[i].name, on).clicked() {
                    c.active = i;
                    self.confirm_delete = false;
                }
            }
        });
        if big(ui, vec2(w, TOUCH), "+ Новий пресет", CARD, TEXT, 16.0).clicked() {
            c.presets.push(common(&c.free_name("Новий пресет")));
            c.active = c.presets.len() - 1;
            self.open_tab(Tab::Preset);
        }
        let half = (w - GAP) / 2.0;
        ui.horizontal(|ui| {
            if big(ui, vec2(half, TOUCH), "Клавіатура", CARD, TEXT, 14.0).clicked() { platform::toggle_keyboard(); }
            if big(ui, vec2(half, TOUCH), "Меню", CARD, TEXT, 14.0).clicked() { platform::toggle_panel(); }
        });
        ui.label(RichText::new(format!("Версія {}", crate::VERSION)).size(13.0).color(MUTED));
    }

    fn main(&mut self, ui: &mut Ui, c: &mut Config, live: &Live) {
        let tabs = [(Tab::Buttons, "Кнопки"), (Tab::Combos, "Комбінації"), (Tab::Sticks, "Стіки"),
            (Tab::Preset, "Пресет"), (Tab::Settings, "Налаштування")];
        let w = (ui.available_width() - GAP * 4.0) / 5.0;
        ui.horizontal(|ui| for (t, name) in tabs {
            if choice(ui, vec2(w, TOUCH), name, self.tab == t).clicked() { self.open_tab(t); }
        });
        ui.add_space(4.0);
        if let Some(n) = &self.note { ui.label(RichText::new(n).color(ACCENT)); }
        egui::ScrollArea::vertical().id_salt(self.tab as u8).auto_shrink([false, false]).show(ui, |ui| match self.tab {
            Tab::Buttons => self.buttons_tab(ui, c, live),
            Tab::Combos => self.combos_tab(ui, c),
            Tab::Sticks => self.sticks_tab(ui, c),
            Tab::Preset => self.preset_tab(ui, c),
            Tab::Settings => self.settings_tab(ui, c, live),
        });
    }

    // ---------- вкладки ----------

    fn buttons_tab(&mut self, ui: &mut Ui, c: &mut Config, live: &Live) {
        const LEFT: [Btn; 10] = [Btn::LT, Btn::LB, Btn::LegionL, Btn::View, Btn::Up, Btn::Down, Btn::Left, Btn::Right, Btn::L3, Btn::Y1];
        const RIGHT: [Btn; 10] = [Btn::RT, Btn::RB, Btn::LegionR, Btn::Menu, Btn::Y, Btn::X, Btn::B, Btn::A, Btn::R3, Btn::Y2];
        let pressed = live.input.pressed();
        if live.legion_space && !c.block_legion_space {
            let w = ui.available_width() - 6.0;
            if row(ui, w, 50.0, "Legion Space теж реагує на кнопки Legion", "Вимкнути його", false) { self.set_block(c, true); }
        }
        pad_warning(ui, c, live);
        let total = ui.available_width() - 6.0;
        let mid = (total * 0.36).clamp(220.0, 420.0);
        let side = (total - mid - GAP * 2.0) / 2.0;
        let p = &c.presets[c.active];
        let mut open = None;
        ui.horizontal_top(|ui| {
            let column = |ui: &mut Ui, list: &[Btn], open: &mut Option<Btn>| {
                ui.vertical(|ui| {
                    ui.set_width(side);
                    for b in list {
                        if button_row(ui, side, *b, p.action(*b), pressed & b.bit() != 0) { *open = Some(*b); }
                    }
                });
            };
            column(ui, &LEFT, &mut open);
            ui.vertical(|ui| {
                ui.set_width(mid);
                if let Some(b) = device(ui, mid, &live.input, p) { open = Some(b); }
                gauges(ui, mid, &live.input);
                ui.label(RichText::new("Торкніться кнопки, щоб змінити її дію. Натисніть її на приставці – вона підсвітиться.").size(14.0).color(MUTED));
                if live.connected && !live.diag.raw_open && cfg!(windows) {
                    ui.label(RichText::new("Кнопок Legion, Y1 та Y2 не видно: немає службового каналу. Надішліть звіт.").size(14.0).color(BAD));
                }
                if big(ui, vec2(mid, TOUCH), "Скопіювати звіт", CARD, TEXT, 15.0).clicked() {
                    ui.ctx().copy_text(report(live));
                    self.note = Some("Звіт скопійовано. Вставте його в чат".into());
                }
            });
            column(ui, &RIGHT, &mut open);
        });
        if let Some(b) = open { let a = p.action(b).clone(); self.edit(Target::Button(b), &a); }
    }

    fn combos_tab(&mut self, ui: &mut Ui, c: &mut Config) {
        ui.label(RichText::new("Кілька кнопок разом виконують окрему дію. Самі кнопки в цей час мовчать. \
            Гра бачитиме їх, лише якщо повну заміну вимкнено.").size(14.0).color(MUTED));
        let w = ui.available_width() - 6.0;
        let own = c.presets[c.active].combos.len();
        let (mut remove, mut flip) = (None, None);
        let side = TOUCH * 2.0;
        let all = c.combo_count();
        for i in (own..all).chain(0..own) {
            if i == own { heading(ui, "Спільні для всіх пресетів"); }
            if i == 0 && all > own { ui.add_space(6.0); heading(ui, "Лише для цього пресета"); }
            let Some(combo) = c.combo(i) else { break };
            let line = ui.horizontal(|ui| {
                let r = row(ui, w - (side + GAP) * 2.0, 58.0, &combo.buttons_label(), &combo.action.label(), false);
                if r { self.captured = 0; self.page = Page::Combo(i); }
                if choice(ui, vec2(side, 58.0), "Для всіх", i >= own).clicked() { flip = Some(i); }
                if big(ui, vec2(side, 58.0), "Видалити", CARD, BAD, 15.0).clicked() { remove = Some(i); }
            });
            if clash_note(ui, c, i) { outline(ui, line.response.rect); }
        }
        if let Some(i) = remove { c.remove_combo(i); } else if let Some(i) = flip { c.toggle_shared(i); }
        if big(ui, vec2(w, 54.0), "+ Додати комбінацію", ACCENT, ON_ACCENT, 17.0).clicked() {
            let list = &mut c.presets[c.active].combos;
            list.push(Combo { buttons: vec![], action: Action::Keys(vec![]) });
            self.captured = 0;
            self.page = Page::Combo(list.len() - 1);
        }
    }

    fn sticks_tab(&mut self, ui: &mut Ui, c: &mut Config) {
        let active = c.active;
        for right in [false, true] {
            let p = &mut c.presets[active];
            let s = if right { &mut p.right } else { &mut p.left };
            heading(ui, if right { "Правий стік" } else { "Лівий стік" });
            let modes = [(StickMode::Pad, "Як геймпад"), (StickMode::Mouse, "Миша"), (StickMode::Scroll, "Прокручування"),
                (StickMode::Keys, "Клавіші"), (StickMode::Off, "Вимкнено")];
            let w = (ui.available_width() - 6.0 - GAP * 4.0) / 5.0;
            ui.horizontal(|ui| for (m, name) in modes {
                if choice(ui, vec2(w, TOUCH), name, s.mode == m).clicked() { s.mode = m; }
            });
            if matches!(s.mode, StickMode::Mouse | StickMode::Scroll) {
                slider(ui, "Швидкість", &mut s.speed, 1.0..=100.0, 1.0, "");
            }
            if !matches!(s.mode, StickMode::Pad | StickMode::Off) {
                let mut dz = s.deadzone * 100.0;
                slider(ui, "Мертва зона", &mut dz, 0.0..=50.0, 1.0, "%");
                s.deadzone = dz / 100.0;
            }
            if s.mode != StickMode::Off {
                let w = (ui.available_width() - 6.0 - GAP) / 2.0;
                ui.horizontal(|ui| {
                    if toggle(ui, w, "Інверсія вгору / вниз", "", s.flip_y) { s.flip_y = !s.flip_y; }
                    if toggle(ui, w, "Інверсія вліво / вправо", "", s.flip_x) { s.flip_x = !s.flip_x; }
                });
            }
            if s.mode == StickMode::Keys {
                let mut open = None;
                let w = (ui.available_width() - 6.0 - GAP) / 2.0;
                for pair in [[0, 1], [2, 3]] {
                    ui.horizontal(|ui| for d in pair {
                        if row(ui, w, 54.0, DIRS[d], &s.dirs[d].label(), false) { open = Some(d); }
                    });
                }
                if let Some(d) = open { let a = s.dirs[d].clone(); self.edit(Target::Dir(right, d), &a); }
            }
            ui.add_space(10.0);
        }
    }

    fn preset_tab(&mut self, ui: &mut Ui, c: &mut Config) {
        let i = c.active;
        heading(ui, "Назва");
        let mut name = c.presets[i].name.clone();
        if text_field(ui, &mut name, "Наприклад, Cyberpunk") {
            // Назва має бути унікальною: за нею кнопки перемикають пресети.
            let busy = c.presets.iter().enumerate().any(|(j, p)| j != i && p.name == name);
            if busy { self.note = Some("Пресет із такою назвою вже є".into()); } else { self.note = None; c.rename(i, &name); }
        }
        ui.add_space(6.0);
        heading(ui, "Вмикати автоматично для ігор і програм");
        let w = ui.available_width() - 6.0;
        let mut remove = None;
        for (n, g) in c.presets[i].games.iter().enumerate() {
            ui.horizontal(|ui| {
                row(ui, w - TOUCH * 2.0 - GAP, 50.0, g, "", false);
                if big(ui, vec2(TOUCH * 2.0, 50.0), "Прибрати", CARD, BAD, 15.0).clicked() { remove = Some(n); }
            });
        }
        if let Some(n) = remove { c.presets[i].games.remove(n); }
        let mut add = None;
        ui.label(RichText::new("Відкриті зараз – торкніться, щоб додати:").size(14.0).color(MUTED));
        ui.horizontal_wrapped(|ui| {
            for a in self.apps.iter().filter(|a| !c.presets[i].games.contains(a)) {
                if chip(ui, a, false).clicked() { add = Some(a.clone()); }
            }
            if chip(ui, "Вибрати файл гри…", false).clicked() {
                add = platform::pick_file().and_then(|p| p.rsplit(['\\', '/']).next().map(str::to_lowercase));
            }
        });
        if ui.add(link("Оновити список")).clicked() { self.apps = platform::running_apps(); }
        if let Some(a) = add {
            // Одна гра – один пресет, інакше незрозуміло, який вмикати.
            for p in &mut c.presets { p.games.retain(|g| *g != a); }
            c.presets[i].games.push(a);
        }
        ui.add_space(10.0);
        let half = vec2((w - GAP) / 2.0, 50.0);
        ui.horizontal(|ui| {
            if big(ui, half, "Створити копію", CARD, TEXT, 16.0).clicked() {
                let mut p = c.presets[i].clone();
                p.name = c.free_name(&format!("{} копія", p.name));
                p.games.clear();
                c.presets.insert(i + 1, p);
                c.active = i + 1;
            }
            let text = if self.confirm_delete { "Точно видалити?" } else { "Видалити пресет" };
            if c.presets.len() > 1 && big(ui, half, text, if self.confirm_delete { BAD } else { CARD },
                if self.confirm_delete { ON_ACCENT } else { BAD }, 16.0).clicked()
            {
                if self.confirm_delete {
                    c.presets.remove(i);
                    c.active = i.min(c.presets.len() - 1);
                }
                self.confirm_delete = !self.confirm_delete;
            }
        });
    }

    fn settings_tab(&mut self, ui: &mut Ui, c: &mut Config, live: &Live) {
        let w = ui.available_width() - 6.0;
        if toggle(ui, w, "Вмикати пресет разом із грою", "Після гри повертається попередній", c.auto_switch) { c.auto_switch = !c.auto_switch; }
        if toggle(ui, w, "Запускати разом із Windows", "Програма стартує в треї, біля годинника", self.autostart) {
            match platform::set_autostart(!self.autostart) {
                Ok(()) => self.autostart = !self.autostart,
                Err(e) => self.note = Some(e),
            }
        }
        let hint = if live.legion_space && c.block_legion_space { "Legion Space ще працює. Вимкніть і ввімкніть цей пункт знову" }
            else { "Кнопки Legion не відкриватимуть його. Режими живлення Lenovo в ньому теж стануть недоступні" };
        if toggle(ui, w, "Вимкнути Legion Space", hint, c.block_legion_space) { self.set_block(c, !c.block_legion_space); }
        if toggle(ui, w, "Не подвоювати стрілки у Провіднику", "Windows сама гортає хрестовиною. Вимкніть, якщо там вона перестане діяти", c.arrows_once) {
            c.arrows_once = !c.arrows_once;
        }
        ui.add_space(8.0);
        heading(ui, "Повна заміна геймпада");
        ui.label(RichText::new("Гра бачить лише те, що ви призначили, без старих натискань. ViGEmBus створює \
            новий геймпад, HidHide ховає від гри справжній. Після встановлення перезавантажте приставку.").size(14.0).color(MUTED));
        let half = (w - GAP) / 2.0;
        ui.horizontal(|ui| for (name, ok, url) in
            [("ViGEmBus", self.drivers.vigem, VIGEM_URL), ("HidHide", self.drivers.hidhide, HIDHIDE_URL)]
        {
            if row(ui, half, 54.0, name, if ok { "Встановлено" } else { "Завантажити" }, ok) && !ok {
                self.note = platform::run(url, "").err();
            }
        });
        let ready = self.drivers.vigem;
        let hint = if ready { "Вмикайте до запуску гри" } else { "Спершу встановіть ViGEmBus" };
        if toggle(ui, w, "Повна заміна", hint, c.virtual_pad) && (ready || c.virtual_pad) { c.virtual_pad = !c.virtual_pad; }
        let hides = c.hide_pad && self.drivers.hidhide;
        let hint = if !self.drivers.hidhide { "Потрібен HidHide. Без нього гра бачить два геймпади" }
            else if hides { "Вимкніть, якщо із заміною джойстик не працює" }
            else { "Зараз гра бачить два геймпади, натискання можуть подвоюватися" };
        if toggle(ui, w, "Ховати справжній геймпад", hint, hides) && self.drivers.hidhide { c.hide_pad = !c.hide_pad; }
        if let Some(e) = &live.error { ui.label(RichText::new(e).color(BAD)); }
        ui.horizontal(|ui| {
            if big(ui, vec2(half, 50.0), "Перевірити драйвери знову", CARD, TEXT, 15.0).clicked() { self.drivers = platform::drivers(); }
            if big(ui, vec2(half, 50.0), "Геймпад зник – повернути", CARD, TEXT, 15.0).clicked() {
                c.virtual_pad = false;
                platform::restore_pad();
            }
        });
        ui.add_space(8.0);
        heading(ui, "Інше");
        let mut zoom = c.zoom * 100.0;
        slider(ui, "Розмір екрана", &mut zoom, 70.0..=180.0, 5.0, "%");
        c.zoom = zoom / 100.0;
        if platform::is_admin() {
            ui.label(RichText::new("Працює з правами адміністратора. Призначені команди теж їх матимуть.").size(14.0).color(MUTED));
        } else if row(ui, w, 58.0, "Перезапустити як адміністратор", "Якщо кнопки не діють у грі, запущеній від адміністратора", false) {
            platform::restart_as_admin();
        }
    }

    /// Тримати конфігурацію заблокованою тут не можна: її змінює сама функція.
    fn set_block(&mut self, c: &mut Config, block: bool) {
        self.note = crate::runtime::block_legion_space(block).err();
        let now = self.shared.config.lock().unwrap();
        (c.block_legion_space, c.legion_service_start) = (now.block_legion_space, now.legion_service_start);
    }

    // ---------- комбінація ----------

    fn combo_page(&mut self, ui: &mut Ui, c: &mut Config, i: usize, live: &Live) {
        let shared = c.is_shared(i);
        let mut flip = false;
        let mut snapshot = c.clone();
        let Some(combo) = c.combo_mut(i) else { self.page = Page::Main; return };
        let mut leave = false;
        ui.horizontal(|ui| {
            leave = big(ui, vec2(130.0, TOUCH), "Готово", ACCENT, ON_ACCENT, 17.0).clicked();
            ui.label(RichText::new(combo.buttons_label()).size(20.0).strong());
        });
        ui.add_space(4.0);
        // Затиснуті разом кнопки стають комбінацією, щойно їх дві чи більше.
        let pressed = live.input.pressed();
        if pressed == 0 { self.captured = 0; } else { self.captured |= pressed; }
        if self.captured.count_ones() >= 2 {
            combo.buttons = Btn::PHYSICAL.into_iter().filter(|b| self.captured & b.bit() != 0).collect();
        }
        egui::ScrollArea::vertical().id_salt("combo").auto_shrink([false, false]).show(ui, |ui| {
            heading(ui, "1. Затисніть кнопки на приставці або виберіть тут");
            let chips = ui.horizontal_wrapped(|ui| for b in Btn::PHYSICAL {
                let on = combo.buttons.contains(&b);
                if chip(ui, b.label(), on).clicked() {
                    if on { combo.buttons.retain(|x| *x != b); } else { combo.buttons.push(b); }
                }
            });
            if combo.buttons.len() < 2 { ui.label(RichText::new("Потрібно щонайменше дві кнопки").color(ACCENT)); }
            snapshot.combo_mut(i).unwrap().clone_from(combo);
            if clash_note(ui, &snapshot, i) { outline(ui, chips.response.rect); }
            ui.add_space(8.0);
            heading(ui, "2. Що має статися");
            let w = ui.available_width() - 6.0;
            if row(ui, w, 60.0, &combo.action.label(), "Змінити", false) {
                let a = combo.action.clone();
                self.edit(Target::Combo(i), &a);
            }
            ui.add_space(8.0);
            heading(ui, "3. Де працює");
            let hint = if shared { "Діє в кожному пресеті" } else { "Зараз діє лише в цьому пресеті" };
            flip = toggle(ui, w, "Для всіх пресетів", hint, shared);
        });
        if leave {
            if combo.buttons.is_empty() { c.remove_combo(i); }
            self.page = Page::Main;
        } else if flip {
            self.page = Page::Combo(c.toggle_shared(i));
        }
    }

    // ---------- вибір дії ----------

    fn action_page(&mut self, ui: &mut Ui, c: &mut Config, target: Target) {
        let names: Vec<String> = c.presets.iter().map(|p| p.name.clone()).collect();
        let virtual_pad = c.virtual_pad;
        let chosen = if let Target::Combo(i) = target { c.combo(i).cloned() } else { None };
        let p = &mut c.presets[c.active];
        let (title, mut action) = match target {
            Target::Button(b) => (b.label().to_string(), p.action(b).clone()),
            Target::Combo(_) => match &chosen {
                Some(x) => (x.buttons_label(), x.action.clone()),
                None => { self.page = Page::Main; return }
            },
            Target::Dir(right, d) => (format!("{} стік: {}", if right { "Правий" } else { "Лівий" }, DIRS[d].to_lowercase()),
                if right { p.right.dirs[d].clone() } else { p.left.dirs[d].clone() }),
        };
        let mut leave = false;
        ui.horizontal(|ui| {
            leave = big(ui, vec2(130.0, TOUCH), "Готово", ACCENT, ON_ACCENT, 17.0).clicked();
            ui.label(RichText::new(title).size(20.0).strong());
            ui.label(RichText::new(action.label()).size(18.0).color(ACCENT));
        });
        ui.add_space(4.0);

        let mut kinds = vec![(Kind::Keys, "Клавіатура"), (Kind::Mouse, "Миша"), (Kind::Pad, "Геймпад"),
            (Kind::Run, "Команда"), (Kind::App, "GoPad"), (Kind::Off, "Вимкнути")];
        if matches!(target, Target::Button(_)) { kinds.push((Kind::Default, "Без змін")); }
        let w = (ui.available_width() - GAP * (kinds.len() - 1) as f32) / kinds.len() as f32;
        ui.horizontal(|ui| for (k, name) in kinds {
            if choice(ui, vec2(w, TOUCH), name, self.kind == k).clicked() {
                self.kind = k;
                match k { Kind::Off => action = Action::Off, Kind::Default => action = Action::Default, _ => {} }
            }
        });
        ui.add_space(4.0);

        egui::ScrollArea::vertical().id_salt("action").auto_shrink([false, false]).show(ui, |ui| match self.kind {
            Kind::Keys => keys_editor(ui, &mut action),
            Kind::Mouse => { ui.horizontal_wrapped(|ui| for m in Mouse::ALL {
                if choice(ui, vec2(220.0, 58.0), m.label(), action == Action::Mouse(m)).clicked() { action = Action::Mouse(m); }
            }); }
            Kind::Pad => {
                if !virtual_pad {
                    ui.label(RichText::new("Щоб натискати іншу кнопку геймпада, увімкніть «Повна заміна» в налаштуваннях.").color(ACCENT));
                }
                ui.horizontal_wrapped(|ui| for b in Btn::PHYSICAL.into_iter().filter(|b| !b.is_extra()).chain([Btn::Guide]) {
                    if choice(ui, vec2(140.0, 54.0), b.label(), action == Action::Pad(b)).clicked() { action = Action::Pad(b); }
                });
            }
            Kind::Run => self.run_editor(ui, &mut action),
            Kind::App => ui.horizontal_wrapped(|ui| {
                for (a, name) in [(Action::ShowApp, "Відкрити / сховати GoPad".to_string()), (Action::Keyboard, "Екранна клавіатура".into()), (Action::Panel, "Праве меню".into()), (Action::NextPreset, "Наступний пресет".into())]
                    .into_iter().chain(names.iter().map(|n| (Action::Preset(n.clone()), format!("Пресет «{n}»"))))
                {
                    if choice(ui, vec2(260.0, 54.0), &name, action == a).clicked() { action = a; }
                }
            }).inner,
            Kind::Off => { ui.label(RichText::new("Кнопка нічого не робитиме. Щоб її не бачила й гра, потрібна «Повна заміна» в налаштуваннях.").color(MUTED)); }
            Kind::Default => { ui.label(RichText::new("Кнопка працює як на звичайному геймпаді.").color(MUTED)); }
        });

        match target {
            Target::Button(b) if action == Action::Default => { p.map.remove(&b); }
            Target::Button(b) => { p.map.insert(b, action); }
            Target::Combo(i) => if let Some(x) = c.combo_mut(i) { x.action = action; },
            Target::Dir(true, d) => p.right.dirs[d] = action,
            Target::Dir(false, d) => p.left.dirs[d] = action,
        }
        if leave { self.page = if let Target::Combo(i) = target { Page::Combo(i) } else { Page::Main }; }
    }

    fn run_editor(&mut self, ui: &mut Ui, action: &mut Action) {
        const READY: [(&str, &str, &str); 9] = [
            ("Провідник", "explorer.exe", ""), ("Параметри", "ms-settings:", ""), ("Калькулятор", "calc.exe", ""),
            ("Блокнот", "notepad.exe", ""), ("Steam", "steam://open/bigpicture", ""), ("Браузер", "https://www.google.com", ""),
            ("Bluetooth", "ms-settings:bluetooth", ""), ("Гучність програм", "ms-settings:apps-volume", ""),
            ("Вимкнути приставку", "shutdown.exe", "/s /t 0"),
        ];
        let (mut path, mut args) = match action { Action::Run { path, args } => (path.clone(), args.clone()), _ => Default::default() };
        ui.horizontal_wrapped(|ui| {
            if chip(ui, "Вибрати програму…", false).clicked() {
                if let Some(f) = platform::pick_file() { path = f; args.clear(); }
            }
            for (name, p, a) in READY {
                if chip(ui, name, path == p).clicked() { path = p.into(); args = a.into(); }
            }
        });
        heading(ui, "Програма, файл або посилання");
        text_field(ui, &mut path, "Наприклад, C:\\Games\\game.exe");
        heading(ui, "Параметри запуску (не обовʼязково)");
        text_field(ui, &mut args, "");
        if !path.is_empty() {
            *action = Action::Run { path: path.trim().trim_matches('"').into(), args };
            if big(ui, vec2(240.0, 50.0), "Спробувати зараз", CARD, TEXT, 16.0).clicked() {
                if let Action::Run { path, args } = action { self.note = platform::run(path, args).err(); }
            }
        } else if matches!(action, Action::Run { .. }) {
            *action = Action::Run { path, args };
        }
        if let Some(n) = &self.note { ui.label(RichText::new(n).color(BAD)); }
    }
}

const DIRS: [&str; 4] = ["Вгору", "Вниз", "Вліво", "Вправо"];

fn keys_editor(ui: &mut Ui, action: &mut Action) {
    let mut chosen = if let Action::Keys(k) = action { k.clone() } else { vec![] };
    let before = chosen.clone();
    let flip = |chosen: &mut Vec<String>, name: &str| {
        if let Some(i) = chosen.iter().position(|k| k == name) { chosen.remove(i); } else { chosen.push(name.into()); }
    };
    let gap = 5.0;
    let total = ui.available_width() - 8.0;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = vec2(gap, gap);
        for r in keys::ROWS {
            // Кожен ряд займає всю ширину, хоч клавіш у ньому різна кількість.
            let units: f32 = r.iter().map(|k| k.width).sum();
            let unit = (total - gap * (r.len() - 1) as f32) / units;
            ui.horizontal(|ui| for k in r {
                let on = chosen.iter().any(|c| c == k.name);
                if choice(ui, vec2(unit * k.width, TOUCH), k.name, on).clicked() { flip(&mut chosen, k.name); }
            });
        }
    });
    ui.horizontal_wrapped(|ui| {
        if chip(ui, "Очистити", false).clicked() { chosen.clear(); }
        ui.label(RichText::new("Можна вибрати кілька клавіш: вони натиснуться разом.").size(14.0).color(MUTED));
    });
    heading(ui, "Готові сполучення");
    ui.horizontal_wrapped(|ui| for (name, combo) in keys::SHORTCUTS {
        let on = chosen.iter().map(String::as_str).eq(combo.iter().copied());
        if chip(ui, &format!("{name}  {}", combo.join("+")), on).clicked() { chosen = combo.iter().map(|s| s.to_string()).collect(); }
    });
    heading(ui, "Гучність, музика та цифровий блок");
    ui.horizontal_wrapped(|ui| for k in keys::EXTRA {
        let on = chosen.iter().any(|c| c == k.name);
        if chip(ui, k.name, on).clicked() { flip(&mut chosen, k.name); }
    });
    if chosen != before { *action = Action::Keys(chosen); }
}

/// Попередження, що ті самі кнопки роблять ще щось. Повертає, чи є збіг.
fn clash_note(ui: &mut Ui, c: &Config, i: usize) -> bool {
    let all = c.clashes(i);
    for x in &all { ui.label(RichText::new(x.text()).size(14.0).color(BAD)); }
    !all.is_empty()
}

/// Червона обводка навколо комбінації зі збігом.
fn outline(ui: &Ui, rect: Rect) {
    ui.painter().rect_stroke(rect.expand2(vec2(1.0, 4.0)), 11.0, Stroke::new(2.0, BAD), egui::StrokeKind::Inside);
}

/// Попередження, коли пресет без драйверів працює не повністю.
fn pad_warning(ui: &mut Ui, c: &Config, live: &Live) {
    if live.virtual_on || !c.enabled || !c.current().needs_pad() { return; }
    ui.label(RichText::new("У грі ще діятимуть і звичайні кнопки геймпада. Щоб прибрати їх, увімкніть «Повна заміна» в налаштуваннях.")
        .size(14.0).color(ACCENT));
}

fn report(live: &Live) -> String {
    let d = &live.diag;
    let x = match d.xinput {
        Some((i, v, p)) => format!("гніздо {i}, {v:04X}:{p:04X}"),
        None => "немає".into(),
    };
    let hex: Vec<String> = d.raw_report.iter().take(32).map(|b| format!("{b:02X}")).collect();
    format!("GoPad {}\nXInput: {x}\nСлужбовий канал (Legion, Y1, Y2): {}\nДані: {}\nПристрої 1A86:\n{}\nОстання програма: {}",
        env!("CARGO_PKG_VERSION"), if d.raw_open { "відкрито" } else { "немає" },
        if hex.is_empty() { "немає".into() } else { hex.join(" ") },
        if d.devices.is_empty() { "немає".into() } else { d.devices.join("\n") },
        live.game.as_deref().unwrap_or("немає"))
}

// ---------- малюнок приставки ----------

/// Схема приставки. Повертає кнопку, якої торкнулися.
fn device(ui: &mut Ui, w: f32, input: &Input, preset: &Preset) -> Option<Btn> {
    let (rect, _) = ui.allocate_exact_size(vec2(w, w * 0.72), Sense::hover());
    let u = w / 100.0;
    let at = |x: f32, y: f32| rect.min + vec2(x * u, y * u);
    let p = ui.painter().clone();
    let pressed = input.pressed();
    let color = |b: Btn| if pressed & b.bit() != 0 { ACCENT } else if *preset.action(b) != Action::Default { Color32::from_rgb(0x8A, 0x5A, 0x33) } else { RAISED };
    let mut hit = None;
    let mut touch = |ui: &mut Ui, r: Rect, b: Btn| {
        if ui.interact(r.expand(1.0), ui.scope_id().with(("dev", b as u8)), Sense::click()).clicked() { hit = Some(b); }
    };
    let font = |s: f32| FontId::proportional((s * u).max(8.0));
    let mut pill = |ui: &mut Ui, x: f32, y: f32, pw: f32, ph: f32, b: Btn, text: &str| {
        let r = Rect::from_min_size(at(x, y), vec2(pw * u, ph * u));
        p.rect_filled(r, 1.8 * u, color(b));
        p.text(r.center(), Align2::CENTER_CENTER, text, font(3.2), TEXT);
        touch(ui, r, b);
    };
    pill(ui, 4.0, 0.0, 15.0, 6.0, Btn::LT, "LT");
    pill(ui, 81.0, 0.0, 15.0, 6.0, Btn::RT, "RT");
    pill(ui, 4.0, 7.0, 15.0, 5.0, Btn::LB, "LB");
    pill(ui, 81.0, 7.0, 15.0, 5.0, Btn::RB, "RB");
    p.rect_filled(Rect::from_min_max(at(0.0, 13.0), at(100.0, 56.0)), 9.0 * u, CARD);
    p.rect_filled(Rect::from_min_max(at(23.0, 17.0), at(77.0, 52.0)), 2.0 * u, BG);
    p.text(at(50.0, 34.5), Align2::CENTER_CENTER, &preset.name, font(4.0), MUTED);
    pill(ui, 13.0, 15.5, 8.0, 4.5, Btn::View, "V");
    pill(ui, 79.0, 15.5, 8.0, 4.5, Btn::Menu, "M");
    pill(ui, 2.5, 50.0, 7.0, 4.5, Btn::LegionL, "L");
    pill(ui, 90.5, 50.0, 7.0, 4.5, Btn::LegionR, "R");
    pill(ui, 22.0, 60.0, 22.0, 8.0, Btn::Y1, "Y1 ззаду");
    pill(ui, 56.0, 60.0, 22.0, 8.0, Btn::Y2, "Y2 ззаду");
    for (cx, cy, b, x, y) in [(11.5, 26.0, Btn::L3, input.lx, input.ly), (88.5, 43.0, Btn::R3, input.rx, input.ry)] {
        p.circle_filled(at(cx, cy), 6.0 * u, BG);
        p.circle_filled(at(cx + x * 2.2, cy - y * 2.2), 4.2 * u, color(b));
        touch(ui, Rect::from_center_size(at(cx, cy), vec2(12.0 * u, 12.0 * u)), b);
    }
    for (dx, dy, b) in [(0.0, -3.7, Btn::Up), (0.0, 3.7, Btn::Down), (-3.7, 0.0, Btn::Left), (3.7, 0.0, Btn::Right)] {
        let r = Rect::from_center_size(at(11.5 + dx, 41.5 + dy), vec2(3.6 * u, 3.6 * u));
        p.rect_filled(r, 0.6 * u, color(b));
        touch(ui, r, b);
    }
    for (dx, dy, b) in [(0.0, -4.6, Btn::Y), (0.0, 4.6, Btn::A), (-4.6, 0.0, Btn::X), (4.6, 0.0, Btn::B)] {
        let c = at(88.5 + dx, 28.0 + dy);
        p.circle_filled(c, 2.6 * u, color(b));
        p.text(c, Align2::CENTER_CENTER, b.label(), font(3.0), TEXT);
        touch(ui, Rect::from_center_size(c, vec2(5.2 * u, 5.2 * u)), b);
    }
    hit
}

/// Живі покази: стіки як кола з точкою, курки як смужки.
fn gauges(ui: &mut Ui, w: f32, i: &Input) {
    let (rect, _) = ui.allocate_exact_size(vec2(w, 118.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 9.0, CARD);
    let half = rect.split_left_right_at_fraction(0.5);
    for (r, x, y, t, stick, trigger) in
        [(half.0, i.lx, i.ly, i.lt, "Лівий", "LT"), (half.1, i.rx, i.ry, i.rt, "Правий", "RT")]
    {
        let r = r.shrink(10.0);
        let radius = 28.0;
        let c = Pos2::new(r.left() + radius + 2.0, r.top() + radius + 2.0);
        p.circle_filled(c, radius, BG);
        p.line_segment([c - vec2(radius, 0.0), c + vec2(radius, 0.0)], Stroke::new(1.0, RAISED));
        p.line_segment([c - vec2(0.0, radius), c + vec2(0.0, radius)], Stroke::new(1.0, RAISED));
        p.circle_filled(c + vec2(x, -y) * (radius - 6.0), 6.0, ACCENT);
        let left = c.x + radius + 10.0;
        for (n, (text, color)) in [(stick.to_string(), TEXT), (format!("X {x:+.2}"), MUTED), (format!("Y {y:+.2}"), MUTED)].into_iter().enumerate() {
            p.text(Pos2::new(left, r.top() + 2.0 + n as f32 * 19.0), Align2::LEFT_TOP, text, FontId::proportional(14.0), color);
        }
        let bar = Rect::from_min_max(Pos2::new(r.left() + 26.0, r.bottom() - 18.0), Pos2::new(r.right(), r.bottom() - 6.0));
        p.text(Pos2::new(r.left(), bar.center().y), Align2::LEFT_CENTER, trigger, FontId::proportional(14.0), TEXT);
        p.rect_filled(bar, 6.0, BG);
        if t > 0.01 { p.rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * t.min(1.0), bar.height())), 6.0, ACCENT); }
    }
}

// ---------- складники ----------

fn style(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.style_mut_of(egui::Theme::Dark, |s| {
        s.spacing.item_spacing = vec2(GAP, GAP);
        s.spacing.interact_size.y = TOUCH;
        s.spacing.slider_width = 320.0;
        s.interaction.selectable_labels = false;
        s.visuals.override_text_color = Some(TEXT);
        s.visuals.panel_fill = BG;
        s.visuals.extreme_bg_color = CARD;
        s.visuals.selection.bg_fill = ACCENT;
        for (_, f) in s.text_styles.iter_mut() { f.size = 16.0; }
    });
}

fn within<R>(ui: &mut Ui, r: Rect, id: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.scope_builder(egui::UiBuilder::new().id_salt(id).max_rect(r).layout(Layout::top_down(Align::Min)), add).inner
}

fn heading(ui: &mut Ui, text: &str) { ui.label(RichText::new(text).size(17.0).strong()); }

fn link(text: &str) -> egui::Button<'_> { egui::Button::new(RichText::new(text).color(ACCENT)).fill(BG).min_size(vec2(0.0, 40.0)) }

fn mix(c: Color32, k: f32) -> Color32 { c.lerp_to_gamma(Color32::WHITE, k) }

/// Кнопка точного розміру; довгий підпис зменшується, а потім скорочується.
fn big(ui: &mut Ui, size: egui::Vec2, text: &str, fill: Color32, color: Color32, font: f32) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(size, Sense::click());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, text));
    let k = if r.is_pointer_button_down_on() { 0.18 } else if r.hovered() { 0.06 } else { 0.0 };
    ui.painter().rect_filled(rect, 9.0, mix(fill, k));
    if r.has_focus() { ui.painter().rect_stroke(rect, 9.0, Stroke::new(2.0, TEXT), StrokeKind::Inside); }
    fit_text(ui, rect.shrink2(vec2(6.0, 0.0)), Align2::CENTER_CENTER, text, font, color);
    r
}

fn fit_text(ui: &Ui, rect: Rect, align: Align2, text: &str, font: f32, color: Color32) {
    let make = |t: &str, f: f32| ui.painter().layout_no_wrap(t.to_string(), FontId::proportional(f), color);
    let mut g = make(text, font);
    if g.size().x > rect.width() { g = make(text, (font * rect.width() / g.size().x).max(font * 0.78)); }
    let mut cut: String = text.into();
    while g.size().x > rect.width() && cut.chars().count() > 1 {
        cut.pop();
        g = make(&format!("{}…", cut.trim_end()), font * 0.78);
    }
    let pos = align.anchor_size(match align { Align2::CENTER_CENTER => rect.center(), Align2::RIGHT_CENTER => rect.right_center(), _ => rect.left_center() }, g.size()).min;
    ui.painter().galley(pos, g, color);
}

fn choice(ui: &mut Ui, size: egui::Vec2, text: &str, on: bool) -> egui::Response {
    big(ui, size, text, if on { ACCENT } else { CARD }, if on { ON_ACCENT } else { TEXT }, 16.0)
}

fn chip(ui: &mut Ui, text: &str, on: bool) -> egui::Response {
    let g = ui.painter().layout_no_wrap(text.into(), FontId::proportional(16.0), TEXT);
    choice(ui, vec2((g.size().x + 30.0).min(ui.max_rect().width()), TOUCH), text, on)
}

/// Рядок: назва ліворуч, значення праворуч. Повертає true після дотику.
fn row(ui: &mut Ui, w: f32, h: f32, left: &str, right: &str, good: bool) -> bool {
    let (rect, r) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{left}: {right}")));
    ui.painter().rect_filled(rect, 9.0, mix(CARD, if r.is_pointer_button_down_on() { 0.15 } else { 0.0 }));
    let inner = rect.shrink2(vec2(14.0, 0.0));
    let (l, rr) = if right.is_empty() { (inner, Rect::NOTHING) } else { inner.split_left_right_at_fraction(0.5) };
    fit_text(ui, l, Align2::LEFT_CENTER, left, 17.0, TEXT);
    if !right.is_empty() { fit_text(ui, rr, Align2::RIGHT_CENTER, right, 15.0, if good { GOOD } else { ACCENT }); }
    r.clicked()
}

fn button_row(ui: &mut Ui, w: f32, b: Btn, a: &Action, pressed: bool) -> bool {
    let (rect, r) = ui.allocate_exact_size(vec2(w, TOUCH), Sense::click());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{}: {}", b.label(), a.label())));
    let fill = if pressed { Color32::from_rgb(0x6A, 0x43, 0x24) } else { CARD };
    ui.painter().rect_filled(rect, 9.0, mix(fill, if r.is_pointer_button_down_on() { 0.15 } else { 0.0 }));
    let (top, bottom) = rect.shrink2(vec2(12.0, 4.0)).split_top_bottom_at_fraction(0.5);
    fit_text(ui, top, Align2::LEFT_CENTER, b.label(), 15.5, TEXT);
    fit_text(ui, bottom, Align2::LEFT_CENTER, &a.label(), 13.5, if *a == Action::Default { MUTED } else { ACCENT });
    r.clicked()
}

fn toggle(ui: &mut Ui, w: f32, title: &str, hint: &str, on: bool) -> bool {
    let (rect, r) = ui.allocate_exact_size(vec2(w, 60.0), Sense::click());
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, title));
    ui.painter().rect_filled(rect, 9.0, CARD);
    let knob = Rect::from_center_size(rect.right_center() - vec2(42.0, 0.0), vec2(52.0, 28.0));
    let (top, bottom) = Rect::from_min_max(rect.min + vec2(14.0, 6.0), Pos2::new(knob.left() - 10.0, rect.bottom() - 6.0)).split_top_bottom_at_fraction(0.54);
    fit_text(ui, top, Align2::LEFT_CENTER, title, 17.0, TEXT);
    fit_text(ui, bottom, Align2::LEFT_CENTER, hint, 14.0, MUTED);
    ui.painter().rect_filled(knob, 14.0, if on { ACCENT } else { RAISED });
    let x = if on { knob.right() - 14.0 } else { knob.left() + 14.0 };
    ui.painter().circle_filled(Pos2::new(x, knob.center().y), 10.0, if on { ON_ACCENT } else { MUTED });
    r.clicked()
}

/// Повзунок із кнопками «менше/більше»: пальцем важко влучити точно.
fn slider(ui: &mut Ui, name: &str, v: &mut f32, range: std::ops::RangeInclusive<f32>, step: f32, unit: &str) {
    ui.horizontal(|ui| {
        ui.add_sized([130.0, TOUCH], egui::Label::new(name));
        if big(ui, vec2(TOUCH, TOUCH), "–", CARD, TEXT, 20.0).clicked() { *v = (*v - step * 5.0).max(*range.start()); }
        ui.add(egui::Slider::new(v, range.clone()).step_by(step as f64).show_value(false));
        if big(ui, vec2(TOUCH, TOUCH), "+", CARD, TEXT, 20.0).clicked() { *v = (*v + step * 5.0).min(*range.end()); }
        ui.label(format!("{v:.0}{unit}"));
    });
}

fn text_field(ui: &mut Ui, s: &mut String, hint: &str) -> bool {
    ui.horizontal(|ui| {
        let w = ui.available_width() - 6.0 - 150.0 - GAP;
        let r = ui.add(egui::TextEdit::singleline(s).hint_text(hint).margin(vec2(12.0, 12.0)).desired_width(w - 24.0));
        if big(ui, vec2(150.0, TOUCH), "Клавіатура", RAISED, TEXT, 15.0).clicked() {
            r.request_focus();
            platform::show_keyboard();
        }
        r.changed()
    }).inner
}
