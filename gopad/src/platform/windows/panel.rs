//! Вікно Пульта.
use super::draw::{self, Align, Canvas, Font, ACCENT, BACK, CARD, MUTED, ON_ACCENT, TEXT};
use super::{hardware, keyboard, links, monitor, *};
use crate::engine::Event;
use crate::links::{key_ok, LinkCmd, Prompt};
use crate::model::Action;
use crate::panel::{self, Act, Body, Cmd, End, Hw, Item, Page, Quick, Slide, Tab, Tile, View, FAN_FLOOR, HEAD, HEIGHT, RAIL, TABS, WIDTH};
use std::cell::RefCell;
use windows_sys::Win32::System::Power::{GetPwrCapabilities, SetSuspendState, SYSTEM_POWER_CAPABILITIES};
use windows_sys::Win32::System::Shutdown::LockWorkStation;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;

const CLASS: &str = "GoPadPanel";
const TICK: usize = 1;
/// Повернути меню, сховане на мить для знімка екрана.
const BACK_AGAIN: usize = 2;
const MOUSE: u32 = u32::MAX;
const RAIL_STEP: f32 = 84.0;

/// Що робить палець, який зараз на екрані.
#[derive(Clone, Copy, PartialEq)]
enum Grab { Undecided, Scroll, Slide(usize), Curve(usize) }

struct Touch { id: u32, start: (f32, f32), last: (f32, f32), grab: Grab, moved: bool }

#[derive(Default)]
struct Panel {
    tab: Tab,
    scale: f32,
    scroll: f32,
    touch: Option<Touch>,
    /// Значення під пальцем, яке ще не надіслано.
    slide: Option<(Slide, u32)>,
    curve: Option<panel::Power>,
    /// Натиск уже був під час попередньої перевірки.
    outside: bool,
    ticks: u32,
    /// Коли востаннє торкалися самого меню.
    own: Option<Instant>,
    /// Що просили зробити першим дотиком.
    asked: Option<(End, Instant)>,
    page: Option<Page>,
    /// Відкрити цю сторінку наступного разу.
    next: Option<Page>,
    typed: String,
    reveal: bool,
    /// Клавіатура GoPad зараз друкує в Пульт. Поле – її мова.
    typing: Option<usize>,
    /// Клавіатуру відкрили ми, тож ми її й сховаємо.
    keyboard: bool,
    /// Пристрій уже попросив код.
    pin: bool,
}

/// Що натиснули на клавіатурі GoPad, поки Пульт чекає на текст.
pub enum Typed { Text(String), Back, Enter, Cancel }

const ASK: Duration = Duration::from_secs(4);

impl Panel {
    fn asked(&self) -> Option<End> { self.asked.filter(|a| a.1.elapsed() < ASK).map(|a| a.0) }
}

thread_local!(static PANEL: RefCell<Panel> = RefCell::new(Panel::default()));

fn with<R>(f: impl FnOnce(&mut Panel) -> R) -> Option<R> { PANEL.with(|p| p.try_borrow_mut().ok().map(|mut p| f(&mut p))) }

pub fn window() -> HWND { unsafe { FindWindowW(wide(CLASS).as_ptr(), std::ptr::null()) } }

pub unsafe fn create(inst: HINSTANCE) { draw::overlay(inst, CLASS, Some(proc), 250); }

pub unsafe fn toggle() {
    let h = window();
    if IsWindowVisible(h) == 0 { show(h) } else { hide(h) }
}

/// Відкриває Пульт одразу на потрібній сторінці; друге натискання ховає.
pub unsafe fn open(page: Page) {
    let h = window();
    if IsWindowVisible(h) == 0 {
        with(|p| p.next = Some(page));
        show(h);
    } else if with(|p| p.page.as_ref() == Some(&page)) == Some(true) { hide(h) } else { go(h, Some(page)) }
}

// ---------- сторінки й введення ----------

pub fn typing() -> bool { with(|p| p.typing.is_some()) == Some(true) }

pub fn typing_layout() -> Option<HKL> { with(|p| p.typing).flatten().map(|l| l as HKL) }

unsafe fn layouts() -> Vec<HKL> {
    let mut l = [std::ptr::null_mut(); 16];
    let n = GetKeyboardLayoutList(l.len() as i32, l.as_mut_ptr());
    l[..n.clamp(0, 16) as usize].to_vec()
}

pub unsafe fn next_layout() {
    let all = layouts();
    with(|p| if let Some(now) = &mut p.typing {
        let i = all.iter().position(|l| *l as usize == *now).map_or(0, |i| i + 1);
        if let Some(l) = all.get(i).or(all.first()) { *now = *l as usize; }
    });
}

/// Паролі й адреси пишуть латиницею, а назви – мовою людини.
unsafe fn start_typing(latin: bool) {
    let english = |l: &HKL| *l as usize & 0x3FF == 9;
    let l = if !latin { keyboard::user_layout() }
        else { layouts().into_iter().find(english).unwrap_or_else(|| LoadKeyboardLayoutW(wide("00000409").as_ptr(), KLF_NOTELLSHELL)) };
    with(|p| p.typing = Some(l as usize));
    let opened = keyboard::open_for_panel();
    with(|p| p.keyboard |= opened);
}

unsafe fn stop_typing() {
    if let Some(opened) = with(|p| p.typing.take().map(|_| std::mem::take(&mut p.keyboard))).flatten() { keyboard::close_for_panel(opened); }
}

pub unsafe fn input(t: Typed) {
    let h = window();
    match t {
        Typed::Text(t) => { with(|p| if p.typed.chars().count() < 200 { p.typed.push_str(&t) }); }
        Typed::Back => { with(|p| p.typed.pop()); }
        Typed::Enter => submit(h),
        Typed::Cancel => stop_typing(),
    }
    InvalidateRect(h, std::ptr::null(), 0);
}

/// Відкриває сторінку всередині Пульта; None – назад до вкладки.
unsafe fn go(h: HWND, page: Option<Page>) {
    stop_typing();
    let own = |i: usize, f: fn(&Quick) -> String| crate::runtime::shared().and_then(|s| s.config.lock().unwrap().tiles.get(i).map(f)).unwrap_or_default();
    let text = match &page {
        Some(Page::Name(i)) => own(*i, |q| if let Quick::Own { name, .. } = q { name.clone() } else { String::new() }),
        Some(Page::Run(i)) => own(*i, |q| if let Quick::Own { action: Action::Run { path, .. }, .. } = q { path.clone() } else { String::new() }),
        _ => String::new(),
    };
    let latin = match &page { Some(Page::Key(_) | Page::Run(_)) => Some(true), Some(Page::Name(_)) => Some(false), _ => None };
    // Кнопка, якій так і не вибрали дії, не лишається.
    if matches!(page, None | Some(Page::Tiles | Page::Add)) {
        if let Some(s) = crate::runtime::shared() { s.config.lock().unwrap().tiles.retain(|t| !t.is_empty()); }
    }
    let radio = page.as_ref().and_then(Page::radio);
    let old = with(|p| {
        let old = p.page.as_ref().and_then(Page::radio);
        (p.page, p.scroll, p.typed, p.reveal) = (page, 0.0, text, false);
        old
    }).flatten();
    if radio != old { links::open(radio); }
    if let Some(latin) = latin { start_typing(latin); }
    InvalidateRect(h, std::ptr::null(), 0);
}

unsafe fn submit(h: HWND) {
    let Some((page, typed)) = with(|p| (p.page.clone(), p.typed.clone())) else { return };
    let Some(s) = crate::runtime::shared() else { return };
    match page {
        Some(Page::Key(ssid)) if key_ok(&typed) => { links::send(LinkCmd::Join(ssid, Some(typed))); go(h, Some(Page::Nets)); }
        Some(Page::Devs) if !typed.is_empty() => { links::send(LinkCmd::Pin(typed)); stop_typing(); with(|p| p.typed.clear()); }
        Some(Page::Name(i)) => {
            if let Some(Quick::Own { name, .. }) = s.config.lock().unwrap().tiles.get_mut(i) { *name = typed.trim().into(); }
            go(h, Some(Page::Tile(i)));
        }
        Some(Page::Run(i)) => {
            let new = panel::target(&typed);
            if let Some(Quick::Own { action: Action::Run { path, args }, .. }) = s.config.lock().unwrap().tiles.get_mut(i) {
                if *path != new { *path = new; args.clear(); }
            }
            go(h, Some(Page::Tile(i)));
        }
        _ => {}
    }
}

/// Правка кнопок швидкого доступу.
unsafe fn edit_tiles(h: HWND, a: Act) {
    let Some(s) = crate::runtime::shared() else { return };
    let mut c = s.config.lock().unwrap();
    let t = &mut c.tiles;
    let page = match a {
        Act::TileMove(from, to) if from < t.len() && to < t.len() => { let q = t.remove(from); t.insert(to, q); Page::Tile(to) }
        Act::TileDrop(i) if i < t.len() => { t.remove(i); Page::Tiles }
        Act::TileAdd(q) => {
            t.push(q);
            let i = t.len() - 1;
            match &t[i] {
                Quick::Own { action: Action::Run { .. }, .. } if t[i].is_empty() => Page::Run(i),
                q if q.is_empty() => Page::Keys(i),
                _ => Page::Tiles,
            }
        }
        Act::TileReset => { for q in Quick::standard() { if !t.contains(&q) { t.push(q); } } Page::Tiles }
        Act::TileKey(i, name) => {
            if let Some(Quick::Own { action: Action::Keys(k), .. }) = t.get_mut(i) {
                if let Some(n) = k.iter().position(|k| k == name) { k.remove(n); } else { k.push(name.into()); }
                // Ctrl, Alt, Shift і Win мають натиснутися першими, хоч би коли їх вибрали.
                k.sort_by_key(|k| !["Ctrl", "Shift", "Alt", "Win", "Правий Ctrl", "Правий Shift", "Правий Alt"].contains(&k.as_str()));
            }
            return;
        }
        Act::TileFile(i) => {
            drop(c);
            with(|p| p.next = Some(Page::Tiles));
            hide(h);
            std::thread::spawn(move || {
                if let Some(path) = pick_file() {
                    let new = Action::Run { path, args: String::new() };
                    let mut c = s.config.lock().unwrap();
                    match c.tiles.get_mut(i) { Some(Quick::Own { action: a @ Action::Run { .. }, .. }) => *a = new, _ => c.tiles.push(Quick::Own { name: String::new(), action: new }) }
                }
                toggle_panel();
            });
            return;
        }
        _ => return,
    };
    drop(c);
    go(h, Some(page));
}

/// Власна кнопка: клавіші – самі, решту виконує той самий код, що й для кнопок геймпада.
unsafe fn own(h: HWND, a: Action) {
    let e = match a {
        Action::Keys(k) => {
            if k.iter().any(|k| k == "PrtSc") { ShowWindow(h, SW_HIDE); SetTimer(h, BACK_AGAIN, 1200, None); }
            return keys(&k);
        }
        Action::Run { path, args } => Event::Run { path, args },
        Action::Preset(p) => Event::Preset(p),
        Action::NextPreset => Event::NextPreset,
        _ => return,
    };
    std::thread::spawn(move || if let Some(e) = crate::runtime::perform(e) { toast("Не вийшло", &e); });
}

unsafe fn show(h: HWND) {
    hardware::show(true);
    if let Some(p) = with(|p| p.next.take()).flatten() { go(h, Some(p)); }
    with(|p| {
        p.scroll = 0.0;
        p.asked = None;
        p.touch = None;
        p.outside = true;
        #[cfg(debug_assertions)]
        if let Some(n) = std::env::var("GOPAD_TAB").ok().and_then(|t| t.parse::<usize>().ok()) { p.tab = TABS[n].0; }
    });
    place(h);
    SetTimer(h, TICK, 60, None);
}

unsafe fn hide(h: HWND) {
    KillTimer(h, TICK);
    KillTimer(h, BACK_AGAIN);
    ShowWindow(h, SW_HIDE);
    go(h, None);
    with(|p| { p.touch = None; p.slide = None; p.curve = None; });
    hardware::show(false);
}

unsafe fn place(h: HWND) {
    let r = draw::game_monitor();
    let (w, ht) = (r.right - r.left, r.bottom - r.top);
    let scale = w.min(ht) as f32 / HEIGHT;
    with(|p| p.scale = scale);
    let pw = (WIDTH * scale) as i32;
    SetWindowPos(h, HWND_TOPMOST, r.right - pw, r.top, pw, ht, SWP_NOACTIVATE | SWP_SHOWWINDOW);
    InvalidateRect(h, std::ptr::null(), 0);
}

/// Збирає вміст з налаштувань, стану заліза й того, що зараз під пальцем.
fn layout(p: &Panel) -> (Vec<Item>, f32) {
    let Some(s) = crate::runtime::shared() else { return (vec![], 0.0) };
    let mut hw = hardware::snapshot();
    let (legion_running, virtual_on) = { let l = s.live.lock().unwrap(); (l.legion_space, l.virtual_on) };
    let links = links::snapshot();
    let c = s.config.lock().unwrap();
    let mut power = p.curve.clone().unwrap_or_else(|| c.power.clone());
    if let Some((Slide::Watts(i), v)) = p.slide {
        power.watts = hw.watts.unwrap_or(power.watts);
        power.set_watts(i, v);
        hw.watts = Some(power.watts);
    }
    let v = View { hw: &hw, power: &power, presets: c.presets.iter().map(|p| p.name.as_str()).collect(), active: c.active,
        monitor: c.monitor, vibration: c.vibration, charge_wanted: c.charge_limit, virtual_on, gyro: &c.presets[c.active].gyro, asked: p.asked(),
        enabled: c.enabled, legion_space: legion_running && !c.block_legion_space,
        page: p.page.as_ref(), links: &links, typed: &p.typed, reveal: p.reveal, tiles: &c.tiles };
    let (mut items, height) = panel::build(p.tab, &v);
    for i in &mut items {
        if let (Body::Slider { id, value, .. }, Some((now, v))) = (&mut i.body, p.slide) { if *id == now { *value = v; } }
    }
    (items, height)
}

fn max_scroll(p: &Panel, height: f32, view: f32) -> f32 { (height - view / p.scale).max(0.0) }

// ---------- дії ----------

/// Змінює живлення так, щоб відштовхнутися від справжнього стану приставки.
fn edit_power(f: impl FnOnce(&mut panel::Power)) {
    let Some(s) = crate::runtime::shared() else { return };
    let hw = hardware::snapshot();
    let mut c = s.config.lock().unwrap();
    let p = &mut c.power;
    if let Some(m) = hw.mode { p.mode = m; }
    if !p.managed { if let Some(w) = hw.watts { p.watts = w; } }
    f(p);
    p.managed = true;
    let p = p.clone();
    drop(c);
    hardware::send(Cmd::Power(p));
}

/// Натискає сполучення для гри: меню фокусу не забирає, тож може лишатися відкритим.
fn keys(names: &[impl AsRef<str>]) {
    let k: Vec<_> = names.iter().filter_map(|n| crate::keys::find(n.as_ref())).collect();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(if k.iter().any(|k| k.name == "PrtSc") { 250 } else { 30 }));
        let press = |down: bool, k: &Key| unsafe { SendInput(1, &key_input(k, down), size_of::<INPUT>() as i32) };
        for k in &k { press(true, k); }
        std::thread::sleep(Duration::from_millis(40));
        for k in k.iter().rev() { press(false, k); }
    });
}

unsafe fn act(h: HWND, a: Act) {
    let Some(s) = crate::runtime::shared() else { return };
    match a {
        Act::Do(c) => { if let Cmd::ChargeLimit(on) = c { s.config.lock().unwrap().charge_limit = Some(on); } if matches!(c, Cmd::Wifi(true) | Cmd::Bluetooth(true)) && with(|p| p.page.is_some()) == Some(true) { links::search_soon(); } hardware::send(c) }
        Act::Mode(m) => edit_power(|p| p.mode = m),
        Act::Fan(f) => edit_power(|p| p.fan = f),
        Act::Preset(i) => { let mut c = s.config.lock().unwrap(); if i < c.presets.len() { c.active = i; } }
        Act::Monitor(n) => { s.config.lock().unwrap().monitor = n; monitor::apply(); }
        Act::Vibration(n) => s.config.lock().unwrap().vibration = n,
        Act::Gyro(g) => { let mut c = s.config.lock().unwrap(); let i = c.active; c.presets[i].gyro = g; }
        Act::OpenApp => { hide(h); show_window(); }
        Act::Elevate => { hide(h); std::thread::spawn(restart_as_admin); }
        Act::BlockLegion => { hide(h); std::thread::spawn(|| if let Err(e) = crate::runtime::block_legion_space(true) { toast("Не вийшло", &e); }); }
        Act::Tile(t) => tile(h, t),
        Act::Own(a) => own(h, a),
        Act::Page(p) => go(h, p),
        Act::Link(c) => {
            if let LinkCmd::Answer(_) = c { stop_typing(); with(|p| p.typed.clear()); }
            // Забута мережа й видалений пристрій зникають, тож повертаємося до списку.
            let list = match c { LinkCmd::Forget(_) | LinkCmd::Join(..) => Some(Page::Nets), LinkCmd::Unpair(_) => Some(Page::Devs), _ => None };
            links::send(c);
            if list.is_some() { go(h, list); }
        }
        Act::Type => start_typing(!matches!(with(|p| p.page.clone()).flatten(), Some(Page::Name(_)))),
        Act::Reveal => { with(|p| p.reveal = !p.reveal); }
        Act::Submit => submit(h),
        Act::Settings(what) => { hide(h); std::thread::spawn(move || run(what, "")); }
        a @ (Act::TileMove(..) | Act::TileDrop(_) | Act::TileAdd(_) | Act::TileReset | Act::TileKey(..) | Act::TileFile(_)) => edit_tiles(h, a),
        Act::End(e) => {
            if e.risky() && with(|p| p.asked()).flatten() != Some(e) {
                with(|p| p.asked = Some((e, Instant::now())));
                return;
            }
            hide(h);
            std::thread::spawn(move || finish(e));
        }
    }
}

fn finish(e: End) {
    // Щоб палець, який щойно піднявся, не розбудив приставку знову.
    std::thread::sleep(Duration::from_millis(700));
    let done = match e {
        End::Sleep => unsafe { sleep() },
        End::Lock => unsafe { LockWorkStation() != 0 },
        End::Restart => shutdown("/r"),
        End::Off => shutdown("/s"),
    };
    if !done { toast("Не вийшло", "Windows відмовила"); }
}

/// Без примусу: програма з незбереженим документом устигне перепитати.
fn shutdown(how: &str) -> bool {
    Command::new("shutdown.exe").args([how, "/t", "0"]).creation_flags(CREATE_NO_WINDOW).status().is_ok_and(|s| s.success())
}

unsafe fn sleep() -> bool {
    let mut c: SYSTEM_POWER_CAPABILITIES = std::mem::zeroed();
    GetPwrCapabilities(&mut c);
    if c.AoAc != 0 {
        // Сучасний режим очікування: Windows засинає, коли гасне екран.
        return PostMessageW(tray_window(), WM_SYSCOMMAND, SC_MONITORPOWER as usize, 2) != 0;
    }
    SetSuspendState(0, 0, 0) != 0
}

unsafe fn tile(h: HWND, t: Tile) {
    let Some(s) = crate::runtime::shared() else { return };
    match t {
        Tile::Remap => { let mut c = s.config.lock().unwrap(); c.enabled = !c.enabled; }
        Tile::Mute => hardware::send(Cmd::Mute),
        Tile::Wifi => go(h, Some(Page::Nets)),
        Tile::Bluetooth => go(h, Some(Page::Devs)),
        // Справжня кнопка Xbox є лише у віртуального геймпада; без нього відкриваємо Game Bar.
        Tile::Xbox if s.live.lock().unwrap().virtual_on => s.guide.store(true, Ordering::SeqCst),
        Tile::Xbox => keys(&["Win", "G"]),
        Tile::Minimize => keys(&["Alt", "Esc"]),
        Tile::Desktop => keys(&["Win", "D"]),
        Tile::CloseApp => keys(&["Alt", "F4"]),
        Tile::Tasks => keys(&["Ctrl", "Shift", "Esc"]),
        Tile::Files => keys(&["Win", "E"]),
        Tile::Keyboard => toggle_keyboard(),
        Tile::Shot => {
            ShowWindow(h, SW_HIDE);
            SetTimer(h, BACK_AGAIN, 1200, None);
            keys(&["Win", "PrtSc"]);
        }
        Tile::Esc => keys(&["Esc"]),
        Tile::Switch => keys(&["Alt", "Tab"]),
        Tile::Full => keys(&["Alt", "Enter"]),
    }
}

/// Яскравість і гучність міняємо одразу, решту – коли палець відпустили.
fn slide(p: &mut Panel, id: Slide, v: u32, done: bool) {
    let changed = p.slide != Some((id, v));
    p.slide = (!done).then_some((id, v));
    match id {
        Slide::Brightness if changed || done => hardware::send(Cmd::Brightness(v as u8)),
        Slide::Volume if changed || done => hardware::send(Cmd::Volume(v as u8)),
        Slide::App(id) if changed || done => hardware::send(Cmd::AppVolume(id, v as u8)),
        Slide::Sleep if done => hardware::send(Cmd::Sleep(v as u8)),
        Slide::Gyro if done => if let Some(s) = crate::runtime::shared() {
            let mut c = s.config.lock().unwrap();
            let i = c.active;
            c.presets[i].gyro.speed = v;
        },
        Slide::Watts(i) if done => edit_power(|p| p.set_watts(i, v)),
        _ => {}
    }
}

fn bend(p: &mut Panel, item: &Item, x: f32, y: f32, point: Option<usize>) -> usize {
    let (near, v) = panel::curve_at(item, x, y);
    let n = point.unwrap_or(near);
    let start = p.curve.take().or_else(|| crate::runtime::shared().map(|s| s.config.lock().unwrap().power.safe(true)));
    if let Some(mut c) = start {
        c.set_curve(n, v);
        p.curve = Some(c);
    }
    n
}

// ---------- дотики ----------

unsafe fn down(h: HWND, id: u32, x: i32, y: i32) {
    with(|p| {
        if p.touch.is_some() { return; }
        let at = (x as f32 / p.scale, y as f32 / p.scale);
        let mut grab = Grab::Undecided;
        if at.0 > RAIL && at.1 > HEAD {
            let (items, _) = layout(p);
            if let Some(i) = items.iter().position(|i| i.has(at.0, at.1 + p.scroll) && matches!(i.body, Body::Curve(_))) {
                grab = Grab::Curve(bend(p, &items[i], at.0, at.1 + p.scroll, None));
            }
        }
        p.touch = Some(Touch { id, start: at, last: at, grab, moved: false });
    });
    InvalidateRect(h, std::ptr::null(), 0);
}

unsafe fn moved(h: HWND, id: u32, x: i32, y: i32, view: f32) {
    let hit = with(|p| {
        let at = (x as f32 / p.scale, y as f32 / p.scale);
        let Some(mut t) = p.touch.take_if(|t| t.id == id) else { return false };
        let (dx, dy) = (at.0 - t.start.0, at.1 - t.start.1);
        let (items, height) = layout(p);
        if t.grab == Grab::Undecided && dx.abs().max(dy.abs()) > 8.0 {
            t.moved = true;
            // Уздовж повзунка – значення, упоперек – прокручування.
            let slider = items.iter().position(|i| i.has(t.start.0, t.start.1 + p.scroll) && matches!(i.body, Body::Slider { .. }));
            t.grab = match slider { Some(i) if dx.abs() > dy.abs() && t.start.1 > HEAD => Grab::Slide(i), _ => Grab::Scroll };
        }
        match t.grab {
            Grab::Scroll => p.scroll = (p.scroll - (at.1 - t.last.1)).clamp(0.0, max_scroll(p, height, view)),
            Grab::Slide(i) => if let Some((id, v)) = items.get(i).and_then(|i| panel::slide_at(i, at.0)) { slide(p, id, v, false); },
            Grab::Curve(n) => if let Some(i) = items.iter().find(|i| matches!(i.body, Body::Curve(_))) { bend(p, i, at.0, at.1 + p.scroll, Some(n)); },
            Grab::Undecided => {}
        }
        t.last = at;
        p.touch = Some(t);
        true
    });
    if hit == Some(true) { InvalidateRect(h, std::ptr::null(), 0); }
}

unsafe fn up(h: HWND, id: u32) {
    let todo = with(|p| {
        let t = p.touch.take_if(|t| t.id == id)?;
        p.own = Some(Instant::now());
        let (items, _) = layout(p);
        match t.grab {
            Grab::Slide(_) => { if let Some((id, v)) = p.slide { slide(p, id, v, true); } None }
            Grab::Curve(_) => { if let Some(c) = p.curve.take() { edit_power(|p| p.curve = c.curve); } None }
            Grab::Undecided if !t.moved => {
                let (x, y) = t.start;
                if x < RAIL {
                    if let Some((tab, ..)) = TABS.get(((y - HEAD - 8.0) / RAIL_STEP) as usize).filter(|_| y > HEAD + 8.0) {
                        p.tab = *tab;
                        p.scroll = 0.0;
                        return Some(Some(Act::Page(None)));
                    }
                    return None;
                }
                if y < HEAD { return (x > WIDTH - 52.0).then_some(None); }
                let i = items.iter().find(|i| i.has(x, y + p.scroll))?;
                match &i.body {
                    Body::Button { act, .. } | Body::Toggle { act, .. } | Body::Tile { act, .. } | Body::Link { act, .. } => Some(Some(act.clone())),
                    Body::Field(_) => Some(Some(Act::Type)),
                    Body::Slider { .. } => { if let Some((id, v)) = panel::slide_at(i, x) { slide(p, id, v, true); } None }
                    _ => None,
                }
            }
            _ => None,
        }
    }).flatten();
    match todo {
        Some(Some(a)) => act(h, a),
        Some(None) => hide(h),
        None => {}
    }
    InvalidateRect(h, std::ptr::null(), 0);
}

/// Мережа чи пристрій просить код – відкриваємо введення без зайвих дотиків.
unsafe fn ask(h: HWND) {
    let Some(page) = with(|p| p.page.clone()).flatten() else { return };
    if page.radio() == Some(true) {
        if let Some(ssid) = links::take_key_request() { go(h, Some(Page::Key(ssid))); }
    } else if page.radio() == Some(false) {
        let enter = links::snapshot().prompt == Some(Prompt::Enter);
        let asked = with(|p| std::mem::replace(&mut p.pin, enter)) == Some(true);
        if enter && !asked { go(h, Some(Page::Devs)); start_typing(true); }
        if !enter && asked { stop_typing(); }
    }
}

/// Дотик поза меню закриває його.
unsafe fn tick(h: HWND) {
    ask(h);
    let pressed = GetAsyncKeyState(VK_LBUTTON as i32) != 0; // і короткий дотик між перевірками
    let mut c = POINT { x: 0, y: 0 };
    GetCursorPos(&mut c);
    let inside = |w: HWND| {
        let mut r: RECT = std::mem::zeroed();
        IsWindowVisible(w) != 0 && GetWindowRect(w, &mut r) != 0 && c.x >= r.left && c.x < r.right && c.y >= r.top && c.y < r.bottom
    };
    let (new, redraw) = with(|p| {
        // Дотик до меню Windows може згодом повторити як клацання там, де лишився курсор миші.
        let own = p.own.is_some_and(|t| t.elapsed() < Duration::from_millis(600));
        let new = pressed && !p.outside && p.touch.is_none() && !own;
        p.outside = pressed;
        p.ticks += 1;
        (new, p.ticks % 8 == 0)
    }).unwrap_or_default();
    if new && !inside(h) && !inside(keyboard::window()) { hide(h); }
    else if redraw { InvalidateRect(h, std::ptr::null(), 0); }
}

unsafe extern "system" fn proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let xy = || (l as i16 as i32, (l >> 16) as i16 as i32);
    let pointer = w as u32 & 0xFFFF;
    let view = || { let mut r: RECT = std::mem::zeroed(); GetClientRect(h, &mut r); r.bottom as f32 };
    match msg {
        WM_MOUSEACTIVATE => return MA_NOACTIVATE as LRESULT,
        WM_POINTERACTIVATE => return PA_NOACTIVATE as LRESULT,
        WM_POINTERDOWN => { let (x, y) = draw::touch_point(h, l); down(h, pointer, x, y); }
        WM_POINTERUPDATE => { let (x, y) = draw::touch_point(h, l); moved(h, pointer, x, y, view()); }
        WM_POINTERUP | WM_POINTERCAPTURECHANGED => up(h, pointer),
        WM_LBUTTONDOWN => { SetCapture(h); let (x, y) = xy(); down(h, MOUSE, x, y); }
        WM_MOUSEMOVE => { let (x, y) = xy(); moved(h, MOUSE, x, y, view()); }
        WM_LBUTTONUP => { ReleaseCapture(); }
        WM_CAPTURECHANGED => up(h, MOUSE),
        WM_MOUSEWHEEL => {
            let step = (w >> 16) as i16 as f32 / 120.0 * 60.0;
            let v = view();
            with(|p| { let (_, height) = layout(p); p.scroll = (p.scroll - step).clamp(0.0, max_scroll(p, height, v)); });
            InvalidateRect(h, std::ptr::null(), 0);
        }
        WM_TIMER if w == BACK_AGAIN => { KillTimer(h, BACK_AGAIN); place(h); }
        WM_TIMER => tick(h),
        WM_DISPLAYCHANGE if IsWindowVisible(h) != 0 => place(h),
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(h, &mut ps);
            let mut r: RECT = std::mem::zeroed();
            GetClientRect(h, &mut r);
            with(|p| paint(dc, p, r.right as f32, r.bottom as f32));
            EndPaint(h, &ps);
        }
        _ => return DefWindowProcW(h, msg, w, l),
    }
    0
}

// ---------- малювання ----------

const TRACK: u32 = 0xFF3B_4757;
const BAD: u32 = 0xFFFF_8B7B;

unsafe fn paint(dc: HDC, p: &mut Panel, w: f32, h: f32) {
    let s = p.scale;
    let mut cv = Canvas::new(dc, w, h);
    let (items, height) = layout(p);
    p.scroll = p.scroll.min(max_scroll(p, height, h));
    let pressed = p.touch.as_ref().filter(|t| t.grab == Grab::Undecided).map(|t| t.start);
    for i in &items {
        let y = i.y - p.scroll;
        if y + i.h < HEAD || y * s > h { continue; }
        let hot = pressed.is_some_and(|(px, py)| px > RAIL && py > HEAD && i.has(px, py + p.scroll));
        body(&mut cv, i, y, s, hot);
    }
    cv.flush();
    head(&mut cv, p, s, w, h);
    cv.finish(dc);
}

unsafe fn head(cv: &mut Canvas, p: &Panel, s: f32, w: f32, h: f32) {
    cv.rect(0.0, 0.0, w, HEAD * s, 0.0, BACK);
    cv.rect(0.0, 0.0, RAIL * s, h, 0.0, BACK);
    cv.line(&[(0.0, 0.0), (0.0, h)], 1.0, TRACK);
    cv.line(&[(RAIL * s, HEAD * s), (RAIL * s, h)], 1.0, CARD);
    for (n, (tab, icon, name)) in TABS.iter().enumerate() {
        let y = HEAD + 8.0 + n as f32 * RAIL_STEP;
        let on = *tab == p.tab;
        if on {
            cv.rect(6.0 * s, y * s, (RAIL - 12.0) * s, (RAIL_STEP - 8.0) * s, 8.0 * s, CARD);
            cv.rect((RAIL - 5.0) * s, (y + 16.0) * s, 4.0 * s, (RAIL_STEP - 40.0) * s, 2.0 * s, ACCENT);
        }
        cv.text(icon, [0.0, (y + 8.0) * s, RAIL * s, 36.0 * s], Align::Center, Font::Icon, 25.0 * s, if on { ACCENT } else { TEXT });
        cv.text(name, [4.0 * s, (y + 46.0) * s, (RAIL - 8.0) * s, 22.0 * s], Align::Center, Font::Plain, 11.5 * s, if on { TEXT } else { MUTED });
    }
    let hw: Hw = hardware::snapshot();
    let mut t: SYSTEMTIME = std::mem::zeroed();
    GetLocalTime(&mut t);
    let row = |x: f32, w: f32| [x * s, 0.0, w * s, HEAD * s];
    cv.text(&format!("{:02}:{:02}", t.wHour, t.wMinute), row(WIDTH - 130.0, 74.0), Align::Right, Font::Bold, 18.0 * s, TEXT);
    if let Some(b) = hw.battery {
        let t = if hw.ac { format!("Батарея {b}%, від мережі") } else { format!("Батарея {b}%") };
        cv.text(&t, row(RAIL + 14.0, 250.0), Align::Left, Font::Plain, 14.0 * s, if hw.ac { 0xFF72_D38F } else { MUTED });
    }
    let (x, y, d) = ((WIDTH - 27.0) * s, HEAD / 2.0 * s, 7.0 * s);
    cv.line(&[(x - d, y - d), (x + d, y + d)], 2.0 * s, TEXT);
    cv.line(&[(x - d, y + d), (x + d, y - d)], 2.0 * s, TEXT);
}

unsafe fn body(cv: &mut Canvas, i: &Item, y: f32, s: f32, hot: bool) {
    let (x, w, h) = (i.x, i.w, i.h);
    let at = |dx: f32, dy: f32, w: f32, h: f32| [(x + dx) * s, (y + dy) * s, w * s, h * s];
    let fill = if hot { TRACK } else { CARD };
    match &i.body {
        Body::Title(t) => cv.text(t, at(0.0, 0.0, w, h), Align::Left, Font::Bold, 21.0 * s, TEXT),
        Body::Heading(t) => cv.text(t, at(0.0, 0.0, w, h), Align::Left, Font::Bold, 15.0 * s, TEXT),
        Body::Note(t, bad) => cv.paragraph(t, at(0.0, 0.0, w, h), 13.0 * s, if *bad { BAD } else { MUTED }),
        Body::Gauge(name, v) => {
            let (cx, cy, r) = ((x + w / 2.0) * s, (y + 38.0) * s, 32.0 * s);
            cv.arc(cx, cy, r, 0.0, 360.0, 6.0 * s, CARD);
            if let Some(v) = v.filter(|v| *v >= 0.005) { cv.arc(cx, cy, r, 90.0, 360.0 * v, 6.0 * s, ACCENT); }
            let t = v.map_or("–".into(), |v| format!("{:.0}%", v * 100.0));
            cv.text(&t, at(0.0, 22.0, w, 32.0), Align::Center, Font::Bold, 15.0 * s, TEXT);
            cv.text(name, at(0.0, 78.0, w, 22.0), Align::Center, Font::Plain, 13.0 * s, MUTED);
        }
        Body::Button { text, on, .. } => {
            cv.rect(x * s, y * s, w * s, h * s, 8.0 * s, if *on { ACCENT } else { fill });
            cv.text(text, at(4.0, 0.0, w - 8.0, h), Align::Center, Font::Bold, 14.0 * s, if *on { ON_ACCENT } else { TEXT });
        }
        Body::Toggle { text, on, .. } => {
            cv.rect(x * s, y * s, w * s, h * s, 8.0 * s, fill);
            cv.text(text, at(14.0, 0.0, w - 90.0, h), Align::Left, Font::Plain, 15.0 * s, TEXT);
            let (sx, sy) = (x + w - 62.0, y + h / 2.0 - 13.0);
            cv.rect(sx * s, sy * s, 48.0 * s, 26.0 * s, 13.0 * s, if *on { ACCENT } else { TRACK });
            cv.circle((sx + if *on { 35.0 } else { 13.0 }) * s, (sy + 13.0) * s, 9.0 * s, if *on { ON_ACCENT } else { MUTED });
        }
        Body::Slider { name, min, max, value, unit, .. } => {
            let (from, len) = panel::track(i);
            let k = (*value - *min) as f32 / (*max - *min).max(1) as f32;
            let cy = (y + h / 2.0) * s;
            cv.rect(x * s, y * s, w * s, h * s, 8.0 * s, CARD);
            cv.text(name, at(12.0, 0.0, 78.0, h), Align::Left, Font::Plain, 13.5 * s, TEXT);
            cv.rect(from * s, cy - 3.0 * s, len * s, 6.0 * s, 3.0 * s, TRACK);
            cv.rect(from * s, cy - 3.0 * s, (len * k).max(1.0) * s, 6.0 * s, 3.0 * s, ACCENT);
            cv.circle((from + len * k) * s, cy, 11.0 * s, TEXT);
            cv.text(&format!("{value}{unit}"), at(w - 58.0, 0.0, 50.0, h), Align::Right, Font::Bold, 14.0 * s, TEXT);
        }
        Body::Tile { icon, text, on, .. } => {
            cv.rect(x * s, y * s, w * s, h * s, 10.0 * s, fill);
            let color = if *on { ACCENT } else { TEXT };
            if icon.is_empty() { cv.text(text, at(0.0, 14.0, w, 50.0), Align::Center, Font::Bold, 24.0 * s, color); }
            else { cv.text(icon, at(0.0, 14.0, w, 50.0), Align::Center, Font::Icon, 32.0 * s, color); }
            cv.text(text, at(4.0, 72.0, w - 8.0, 28.0), Align::Center, Font::Plain, 13.0 * s, color);
        }
        Body::Link { icon, text, sub, on, .. } => {
            cv.rect(x * s, y * s, w * s, h * s, 8.0 * s, fill);
            let color = if *on { ACCENT } else { TEXT };
            cv.text(icon, at(6.0, 0.0, 40.0, h), Align::Center, Font::Icon, 20.0 * s, color);
            cv.text(text, at(52.0, 7.0, w - 62.0, 23.0), Align::Left, Font::Bold, 15.0 * s, color);
            cv.text(sub, at(52.0, 30.0, w - 62.0, 18.0), Align::Left, Font::Plain, 12.0 * s, MUTED);
        }
        Body::Field(t) => {
            cv.rect(x * s, y * s, w * s, h * s, 8.0 * s, ACCENT);
            cv.rect((x + 1.5) * s, (y + 1.5) * s, (w - 3.0) * s, (h - 3.0) * s, 7.0 * s, CARD);
            // Довгий текст: видно його кінець, де зараз і друкують.
            let n = t.chars().count();
            let tail: String = t.chars().skip(n.saturating_sub(34)).collect();
            cv.text(&format!("{tail}|"), at(14.0, 0.0, w - 28.0, h), Align::Left, Font::Plain, 17.0 * s, TEXT);
        }
        Body::Curve(c) => {
            cv.rect(x * s, y * s, w * s, h * s, 8.0 * s, CARD);
            let (px, _, pw, ph) = panel::plot(i);
            let py = y + 12.0;
            let pt = |n: usize, v: u8| ((px + pw * n as f32 / 9.0) * s, (py + ph * (1.0 - v as f32 / 100.0)) * s);
            for v in [0, 50, 100] {
                cv.line(&[pt(0, v), pt(9, v)], 1.0, TRACK);
                cv.text(&format!("{v}%"), at(2.0, 12.0 + ph * (1.0 - v as f32 / 100.0) - 9.0, 28.0, 18.0), Align::Right, Font::Plain, 10.5 * s, MUTED);
            }
            for n in 0..10 {
                cv.line(&[pt(n, 0), pt(n, 100)], 1.0, TRACK);
                cv.text(&format!("{}°", (n + 1) * 10), at(34.0 + pw * n as f32 / 9.0 - 18.0, h - 24.0, 36.0, 20.0), Align::Center, Font::Plain, 11.0 * s, MUTED);
            }
            let floor: Vec<_> = (0..10).map(|n| pt(n, FAN_FLOOR[n])).collect();
            cv.line(&floor, 1.5 * s, 0xFF7A_4E2A);
            let line: Vec<_> = (0..10).map(|n| pt(n, c[n])).collect();
            cv.line(&line, 2.5 * s, ACCENT);
            for (a, b) in line { cv.circle(a, b, 6.5 * s, TEXT); }
        }
    }
}

