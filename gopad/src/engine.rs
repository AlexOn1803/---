//! Перепризначення: зі стану геймпада робить стан клавіш, миші й віртуального геймпада.
//! Не звертається до системи, тому перевіряється тестами.

use crate::keys::{self, Key};
use crate::model::*;

/// Скільки чекати на решту комбінації, перш ніж виконати дію самої кнопки.
const COMBO_WINDOW_MS: f64 = 70.0;
/// Тривалість «натискання», коли кнопку вже відпущено.
const TAP_MS: f64 = 50.0;
const WHEEL_REPEAT_MS: f64 = 110.0;
const TRIGGER_ON: f32 = 0.3;
const DIR_ON: f32 = 0.4;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Input {
    pub buttons: u32,
    pub lx: f32, pub ly: f32, pub rx: f32, pub ry: f32,
    pub lt: f32, pub rt: f32,
    /// Оберти приставки, градусів за секунду: праворуч і вгору.
    pub gyro: [f32; 2],
}

impl Input {
    /// Кнопки разом із натиснутими курками.
    pub fn pressed(&self) -> u32 {
        let mut b = self.buttons & !(Btn::LT.bit() | Btn::RT.bit());
        if self.lt > TRIGGER_ON { b |= Btn::LT.bit(); }
        if self.rt > TRIGGER_ON { b |= Btn::RT.bit(); }
        b
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Run { path: String, args: String },
    Preset(String),
    NextPreset,
    ShowApp,
    Keyboard,
    Panel,
}

#[derive(Clone, Default)]
pub struct Output {
    pub keys: Vec<&'static Key>,
    pub mouse: Vec<Mouse>,
    pub pad: Input,
    pub dx: f32, pub dy: f32,
    /// Оберти коліщатка: вгору/вправо – додатні.
    pub wheel: f32, pub hwheel: f32,
    pub events: Vec<Event>,
}

const STICK_SOURCES: usize = 8;

#[derive(Clone, Copy, Default)]
struct BtnState {
    since: f64,
    /// Кнопка вже пішла на комбінацію (або була затиснута під час зміни пресета).
    used: bool,
    tap_until: f64,
}

#[derive(Default)]
pub struct Engine {
    prev: u32,
    btns: [BtnState; Btn::COUNT],
    combos: Vec<bool>,
    was: Vec<bool>,
    wheel_at: Vec<f64>,
    gyro: Level,
}

/// Датчик і в спокої показує невеликі оберти. Коли приставка лежить нерухомо, запамʼятовуємо їх і віднімаємо.
#[derive(Default)]
struct Level { mean: [f32; 2], zero: [f32; 2], still: f32 }

impl Level {
    const NOISE: f32 = 0.8;
    const MAX_ZERO: f32 = 8.0;

    fn turn(&mut self, raw: [f32; 2], dt: f32) -> [f32; 2] {
        let calm = (0..2).all(|i| (raw[i] - self.mean[i]).abs() < Self::NOISE && self.mean[i].abs() < Self::MAX_ZERO);
        self.still = if calm { self.still + dt } else { 0.0 };
        for i in 0..2 {
            self.mean[i] += (raw[i] - self.mean[i]) * (dt * 4.0).min(1.0);
            if self.still > 1.0 { self.zero[i] += (self.mean[i] - self.zero[i]) * (dt * 4.0).min(1.0); }
        }
        let v = [raw[0] - self.zero[0], raw[1] - self.zero[1]];
        // Тремтіння рук біля нуля пригашуємо, а не відрізаємо.
        let k = v[0].hypot(v[1]).min(1.0);
        [v[0] * k, v[1] * k]
    }
}

impl Engine {
    /// Після зміни пресета вже затиснуті кнопки мовчать, доки їх не відпустять.
    pub fn reset(&mut self) {
        self.combos.clear();
        self.was.clear();
        self.wheel_at.clear();
        for (i, b) in self.btns.iter_mut().enumerate() {
            b.used = self.prev & (1 << i) != 0;
            b.tap_until = 0.0;
        }
    }

    pub fn step(&mut self, now: f64, dt: f32, input: &Input, p: &Preset) -> Output {
        let phys = input.pressed();
        let new = phys & !self.prev;
        let sources = Btn::COUNT + STICK_SOURCES + p.combos.len();
        self.combos.resize(p.combos.len(), false);
        self.was.resize(sources, false);
        self.wheel_at.resize(sources, 0.0);
        let mut out = Output::default();

        for b in Btn::PHYSICAL {
            if new & b.bit() != 0 {
                self.btns[b as usize] = BtnState { since: now, ..Default::default() };
            }
        }

        // Комбінації. Довша перекриває коротшу, а стартує лише від нового натискання.
        let masks: Vec<u32> = p.combos.iter().map(Combo::mask).collect();
        let valid = |m: u32| m.count_ones() >= 2;
        let members = masks.iter().filter(|m| valid(**m)).fold(0, |a, m| a | m);
        for (i, &m) in masks.iter().enumerate() {
            let held = valid(m) && phys & m == m;
            let covered = masks.iter().any(|&o| o != m && o & m == m && valid(o) && phys & o == o);
            if !held || covered {
                self.combos[i] = false;
            } else if new & m != 0 {
                self.combos[i] = true;
                for b in Btn::PHYSICAL {
                    if m & b.bit() != 0 { self.btns[b as usize].used = true; }
                }
            }
        }

        for b in Btn::PHYSICAL {
            let i = b as usize;
            let action = p.action(b);
            let down = phys & b.bit() != 0;
            let released = !down && self.prev & b.bit() != 0;
            let member = members & b.bit() != 0;
            // Команди й сполучення на кнопці, що входить у комбінацію, чекають відпускання:
            // інакше вони спрацювали б, поки людина тягнеться до другої кнопки.
            let on_release = member
                && (action.is_one_shot() || matches!(action, Action::Keys(k) if k.len() > 1));
            let st = &mut self.btns[i];
            let waited = now - st.since >= COMBO_WINDOW_MS;
            if released && !st.used && member && (on_release || !self.was[i]) {
                st.tap_until = now + TAP_MS;
            }
            let held = down && !st.used && (!member || (!on_release && waited));
            let active = held || now < st.tap_until;
            let analog = match b { Btn::LT => input.lt, Btn::RT => input.rt, _ => 1.0 };
            let action = if *action == Action::Default { Action::Pad(b) } else { action.clone() };
            self.apply(i, active, &action, if held { analog } else { 1.0 }, now, &mut out);
        }

        // Незмінений курок передаємо плавно, від самого початку ходу.
        for (b, v) in [(Btn::LT, input.lt), (Btn::RT, input.rt)] {
            let plain = matches!(p.action(b), Action::Default) && members & b.bit() == 0;
            if plain && !self.btns[b as usize].used {
                if b == Btn::LT { out.pad.lt = out.pad.lt.max(v) } else { out.pad.rt = out.pad.rt.max(v) }
            }
        }

        for (n, (stick, x, y)) in
            [(&p.left, input.lx, input.ly), (&p.right, input.rx, input.ry)].into_iter().enumerate()
        {
            let x = if stick.flip_x { -x } else { x };
            let y = if stick.flip_y { -y } else { y };
            let (sx, sy) = deadzone(x, y, stick.deadzone);
            let mut dirs = [false; 4];
            match stick.mode {
                StickMode::Pad => {
                    // Мертву зону гри не чіпаємо: у неї є власна.
                    if n == 0 { (out.pad.lx, out.pad.ly) = (x, y) } else { (out.pad.rx, out.pad.ry) = (x, y) }
                }
                StickMode::Mouse => {
                    let len = sx.hypot(sy);
                    let v = (150.0 + stick.speed * 28.0) * len * dt; // квадратична крива: точність біля центру
                    out.dx += sx * v;
                    out.dy -= sy * v;
                }
                StickMode::Scroll => {
                    let v = (2.0 + stick.speed * 0.5) * dt;
                    out.wheel += sy * sy.abs() * v;
                    out.hwheel += sx * sx.abs() * v;
                }
                StickMode::Keys => dirs = [sy > DIR_ON, sy < -DIR_ON, sx < -DIR_ON, sx > DIR_ON],
                StickMode::Off => {}
            }
            for (d, on) in dirs.into_iter().enumerate() {
                self.apply(Btn::COUNT + n * 4 + d, on, &stick.dirs[d], 1.0, now, &mut out);
            }
        }

        let turn = self.gyro.turn(input.gyro, dt);
        let g = &p.gyro;
        if g.mode != GyroMode::Off && g.hold.is_none_or(|b| phys & b.bit() != 0) {
            let x = if g.flip_x { -turn[0] } else { turn[0] };
            let y = if g.flip_y { -turn[1] } else { turn[1] };
            if g.mode == GyroMode::Mouse {
                let k = g.speed as f32 * 0.4 * dt;
                out.dx += x * k;
                out.dy -= y * k;
            } else {
                // Ігри не помічають малих відхилень стіка, тож починаємо одразу за їхньою мертвою зоною.
                let len = x.hypot(y);
                let k = len * g.speed as f32 / 6000.0;
                if len > 1.0 {
                    let push = (0.15 + k).min(1.0) / len;
                    out.pad.rx = (out.pad.rx + x * push).clamp(-1.0, 1.0);
                    out.pad.ry = (out.pad.ry + y * push).clamp(-1.0, 1.0);
                }
            }
        }

        for (i, c) in p.combos.iter().enumerate() {
            self.apply(Btn::COUNT + STICK_SOURCES + i, self.combos[i], &c.action, 1.0, now, &mut out);
        }

        self.prev = phys;
        out
    }

    fn apply(&mut self, src: usize, active: bool, action: &Action, analog: f32, now: f64, out: &mut Output) {
        let edge = active && !self.was[src];
        self.was[src] = active;
        if !active { return; }
        match action {
            Action::Default | Action::Off => {}
            Action::Pad(Btn::LT) => out.pad.lt = out.pad.lt.max(analog),
            Action::Pad(Btn::RT) => out.pad.rt = out.pad.rt.max(analog),
            Action::Pad(b) if b.is_extra() => {}
            Action::Pad(b) => out.pad.buttons |= b.bit(),
            Action::Keys(names) => {
                for key in names.iter().filter_map(|n| keys::find(n)) {
                    if !out.keys.iter().any(|k| std::ptr::eq(*k, key) || k.name == key.name) { out.keys.push(key); }
                }
            }
            Action::Mouse(m @ (Mouse::WheelUp | Mouse::WheelDown)) => {
                if edge || now >= self.wheel_at[src] {
                    out.wheel += if *m == Mouse::WheelUp { 1.0 } else { -1.0 };
                    self.wheel_at[src] = now + WHEEL_REPEAT_MS;
                }
            }
            Action::Mouse(m) => if !out.mouse.contains(m) { out.mouse.push(*m) },
            Action::Run { path, args } if edge && !path.is_empty() =>
                out.events.push(Event::Run { path: path.clone(), args: args.clone() }),
            Action::Preset(n) if edge => out.events.push(Event::Preset(n.clone())),
            Action::NextPreset if edge => out.events.push(Event::NextPreset),
            Action::ShowApp if edge => out.events.push(Event::ShowApp),
            Action::Keyboard if edge => out.events.push(Event::Keyboard),
            Action::Panel if edge => out.events.push(Event::Panel),
            _ => {}
        }
    }
}

/// Кругла мертва зона; за її межею рух починається з нуля, без ривка.
fn deadzone(x: f32, y: f32, dz: f32) -> (f32, f32) {
    let len = x.hypot(y);
    if len <= dz || len == 0.0 { return (0.0, 0.0); }
    let scale = ((len - dz) / (1.0 - dz)).min(1.0) / len;
    (x * scale, y * scale)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Rig { e: Engine, p: Preset, t: f64 }

    impl Rig {
        fn new(map: &[(Btn, Action)], combos: &[(&[Btn], Action)]) -> Rig {
            let mut p = Preset::default();
            p.map.extend(map.iter().cloned());
            p.combos = combos.iter().map(|(b, a)| Combo { buttons: b.to_vec(), action: a.clone() }).collect();
            Rig { e: Engine::default(), p, t: 1000.0 }
        }
        /// Тримає кнопки `ms` мілісекунд; повертає всі кроки.
        fn hold(&mut self, b: &[Btn], ms: u32) -> Vec<Output> {
            let mut i = Input { buttons: b.iter().fold(0, |m, b| m | b.bit()), ..Default::default() };
            if b.contains(&Btn::LT) { i.lt = 1.0 }
            if b.contains(&Btn::RT) { i.rt = 1.0 }
            self.run(i, ms)
        }
        fn run(&mut self, i: Input, ms: u32) -> Vec<Output> {
            (0..ms / 4).map(|_| { self.t += 4.0; self.e.step(self.t, 0.004, &i, &self.p) }).collect()
        }
    }

    fn key(n: &str) -> Action { Action::keys(&[n]) }
    fn names(o: &Output) -> Vec<&str> { o.keys.iter().map(|k| k.name).collect() }
    fn ever(v: &[Output], n: &str) -> bool { v.iter().any(|o| names(o).contains(&n)) }
    fn events(v: &[Output]) -> usize { v.iter().map(|o| o.events.len()).sum() }

    #[test]
    fn key_is_held_with_button() {
        let mut r = Rig::new(&[(Btn::A, key("Space"))], &[]);
        assert!(r.hold(&[Btn::A], 100).iter().all(|o| names(o) == ["Space"] && o.pad.buttons == 0));
        assert!(r.hold(&[], 8).iter().all(|o| o.keys.is_empty()));
    }

    #[test]
    fn untouched_buttons_pass_through_and_can_be_swapped() {
        let mut r = Rig::new(&[(Btn::A, Action::Pad(Btn::B)), (Btn::X, Action::Off)], &[]);
        assert_eq!(r.hold(&[Btn::A, Btn::X, Btn::Y], 8)[0].pad.buttons, Btn::B.bit() | Btn::Y.bit());
        assert_eq!(r.hold(&[Btn::Y1], 8)[0].pad.buttons, 0);
    }

    #[test]
    fn triggers_stay_analog_and_can_move() {
        let mut r = Rig::new(&[(Btn::LT, Action::Pad(Btn::RT))], &[]);
        let o = &r.run(Input { rt: 0.1, ..Default::default() }, 8)[0];
        assert_eq!(o.pad.rt, 0.1);
        let o = &r.run(Input { lt: 0.6, ..Default::default() }, 8)[0];
        assert_eq!((o.pad.lt, o.pad.rt), (0.0, 0.6));
    }

    #[test]
    fn combo_replaces_single_actions() {
        let mut r = Rig::new(&[(Btn::A, key("1")), (Btn::B, key("2"))], &[(&[Btn::A, Btn::B], key("Q"))]);
        let mut v = r.hold(&[Btn::A], 40);
        v.extend(r.hold(&[Btn::A, Btn::B], 200));
        v.extend(r.hold(&[Btn::B], 200));
        v.extend(r.hold(&[], 100));
        assert!(ever(&v, "Q") && !ever(&v, "1") && !ever(&v, "2"));
        assert!(ever(&r.hold(&[Btn::B], 200), "2"));
    }

    #[test]
    fn quick_tap_of_combo_member_still_works() {
        let mut r = Rig::new(&[(Btn::A, key("1"))], &[(&[Btn::A, Btn::B], key("Q"))]);
        assert!(!ever(&r.hold(&[Btn::A], 40), "1"));
        let v = r.hold(&[], 200);
        assert!(ever(&v, "1") && v.last().unwrap().keys.is_empty());
    }

    #[test]
    fn long_hold_of_combo_member_is_continuous() {
        let mut r = Rig::new(&[(Btn::A, key("1"))], &[(&[Btn::A, Btn::B], key("Q"))]);
        assert_eq!(names(r.hold(&[Btn::A], 300).last().unwrap()), ["1"]);
        assert!(!ever(&r.hold(&[], 200), "1"));
    }

    #[test]
    fn modifier_button_waits_for_release() {
        let mut r = Rig::new(&[(Btn::LegionL, Action::ShowApp)],
            &[(&[Btn::LegionL, Btn::X], key("Q")), (&[Btn::LegionL, Btn::Y], key("E"))]);
        // Утримали, натиснули X, потім Y – GoPad не відкрився.
        let mut v = r.hold(&[Btn::LegionL], 900);
        v.extend(r.hold(&[Btn::LegionL, Btn::X], 100));
        v.extend(r.hold(&[Btn::LegionL], 100));
        v.extend(r.hold(&[Btn::LegionL, Btn::Y], 100));
        v.extend(r.hold(&[], 200));
        assert!(ever(&v, "Q") && ever(&v, "E"));
        assert_eq!(events(&v), 0);
        // Просто натиснули – відкрився рівно один раз.
        r.hold(&[Btn::LegionL], 100);
        assert_eq!(events(&r.hold(&[], 200)), 1);
    }

    #[test]
    fn longer_combo_wins_and_shorter_does_not_fire_on_release() {
        let mut r = Rig::new(&[], &[(&[Btn::LB, Btn::A], key("Q")), (&[Btn::LB, Btn::A, Btn::B], key("E"))]);
        let mut v = r.hold(&[Btn::LB, Btn::A, Btn::B], 100);
        v.extend(r.hold(&[Btn::LB, Btn::A], 100));
        assert!(ever(&v, "E") && !ever(&v, "Q"));
    }

    #[test]
    fn single_button_combo_is_ignored() {
        let mut r = Rig::new(&[(Btn::A, key("1"))], &[(&[Btn::A], key("Q")), (&[], key("E"))]);
        let v = r.hold(&[Btn::A], 100);
        assert!(ever(&v, "1") && !ever(&v, "Q") && !ever(&v, "E"));
    }

    #[test]
    fn command_runs_once_per_press() {
        let run = Action::Run { path: "calc.exe".into(), args: String::new() };
        let mut r = Rig::new(&[(Btn::Y1, run)], &[]);
        assert_eq!(events(&r.hold(&[Btn::Y1], 500)), 1);
        r.hold(&[], 50);
        assert_eq!(events(&r.hold(&[Btn::Y1], 500)), 1);
    }

    #[test]
    fn held_buttons_are_silent_after_preset_change() {
        let mut r = Rig::new(&[(Btn::A, key("1"))], &[]);
        r.hold(&[Btn::A], 50);
        r.e.reset();
        assert!(!ever(&r.hold(&[Btn::A], 100), "1"));
        r.hold(&[], 20);
        assert!(ever(&r.hold(&[Btn::A], 100), "1"));
    }

    #[test]
    fn sticks_drive_mouse_keys_and_wheel() {
        let mut r = Rig::new(&[], &[]);
        r.p.left.mode = StickMode::Keys;
        r.p.right.mode = StickMode::Mouse;
        let v = r.run(Input { lx: 0.7, ly: 0.7, rx: 1.0, ry: 1.0, ..Default::default() }, 8);
        assert_eq!(names(&v[0]), ["W", "D"]);
        assert!(v[0].dx > 0.0 && v[0].dy < 0.0 && v[0].pad == Input::default());
        let v = r.run(Input { rx: 0.05, lx: 0.05, ..Default::default() }, 8);
        assert!(v[0].dx == 0.0 && v[0].keys.is_empty());
        r.p.left.mode = StickMode::Scroll;
        assert!(r.run(Input { ly: -1.0, ..Default::default() }, 8)[0].wheel < 0.0);
    }

    #[test]
    fn flipped_stick_reverses_every_mode() {
        let mut r = Rig::new(&[], &[]);
        let i = Input { rx: 1.0, ry: 1.0, ..Default::default() };
        r.p.right.flip_y = true;
        r.p.right.mode = StickMode::Mouse;
        let v = r.run(i, 8);
        assert!(v[0].dx > 0.0 && v[0].dy > 0.0);
        r.p.right.flip_x = true;
        assert!(r.run(i, 8)[0].dx < 0.0);
        r.p.right.mode = StickMode::Scroll;
        assert!(r.run(i, 8)[0].wheel < 0.0);
        r.p.right.mode = StickMode::Pad;
        let v = r.run(i, 8);
        assert_eq!((v[0].pad.rx, v[0].pad.ry), (-1.0, -1.0));
    }

    #[test]
    fn wheel_button_repeats() {
        let mut r = Rig::new(&[(Btn::Up, Action::Mouse(Mouse::WheelUp))], &[]);
        let n: f32 = r.hold(&[Btn::Up], 500).iter().map(|o| o.wheel).sum();
        assert!((4.0..=6.0).contains(&n), "{n}");
    }

    #[test]
    fn gyro_moves_only_when_turning() {
        let mut p = Preset { gyro: Gyro { mode: GyroMode::Mouse, ..Default::default() }, ..Default::default() };
        let mut e = Engine::default();
        let run = |e: &mut Engine, p: &Preset, gyro, buttons, n| {
            let mut sum = (0.0, 0.0, 0.0);
            for i in 0..n {
                let o = e.step(i as f64 * 4.0, 0.004, &Input { gyro, buttons, ..Default::default() }, p);
                sum = (sum.0 + o.dx, sum.1 + o.dy, o.pad.rx);
            }
            sum
        };
        run(&mut e, &p, [2.0, -1.0], 0, 1500); // зсув нуля в спокої
        let rest = run(&mut e, &p, [2.0, -1.0], 0, 250);
        assert!(rest.0.abs() < 0.5 && rest.1.abs() < 0.5, "{rest:?}");
        let turn = run(&mut e, &p, [92.0, -1.0], 0, 250); // 90 градусів праворуч
        assert!((turn.0 - 1800.0).abs() < 60.0 && turn.1.abs() < 20.0, "{turn:?}");
        p.gyro.hold = Some(Btn::LB);
        assert_eq!(run(&mut e, &p, [92.0, 40.0], 0, 10).0, 0.0);
        assert!(run(&mut e, &p, [92.0, 40.0], Btn::LB.bit(), 10).1 < 0.0); // вгору
        p.gyro = Gyro { mode: GyroMode::Stick, flip_x: true, ..Default::default() };
        assert!(run(&mut e, &p, [92.0, 0.0], 0, 10).2 < -0.5);
    }
}
