//! Екранна клавіатура: розкладка й стан. Малює та надсилає клавіші `platform/windows/keyboard.rs`.
#![cfg_attr(not(windows), allow(dead_code))]

/// Клавіша на рівні заліза: літеру на ній визначає мова Windows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Code { pub scan: u16, pub ext: bool }

const fn c(scan: u16) -> Code { Code { scan, ext: false } }
const fn x(scan: u16) -> Code { Code { scan, ext: true } }

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mod { Shift, Ctrl, Alt, AltGr, Win, Fn }
pub const MODS: usize = 6;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Icon { Back, Left, Right, Up, Down, Win, Close, Dock, Emoji }

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Face {
    /// Напис бере з мови Windows.
    Char,
    Text(&'static str),
    Icon(Icon),
    Lang,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum What {
    /// Код і що замість нього разом із Fn.
    Key(Code, Option<(Code, &'static str)>),
    Mod(Mod),
    Lang, App, Emoji, Dock, Close,
}

#[derive(Clone, Copy, Debug)]
pub struct Cell { pub x: f32, pub y: f32, pub w: f32, pub h: f32, pub what: What, pub face: Face }

/// Розміри всієї клавіатури в умовних клавішах.
pub const WIDTH: f32 = 15.4;
const HEAD: f32 = 0.62;
const DIGITS: f32 = 0.75;
pub const HEIGHT: f32 = HEAD + DIGITS + 4.0;

pub const LANG: [Code; 2] = [x(0x5B), c(0x39)];
pub const EMOJI: [Code; 2] = [x(0x5B), c(0x34)];

pub fn layout() -> Vec<Cell> {
    let mut out = vec![];
    let mut row = |mut at: f32, y: f32, h: f32, keys: Vec<(f32, What, Face)>| {
        for (w, what, face) in keys {
            out.push(Cell { x: at, y, w, h, what, face });
            at += w;
        }
    };
    let ch = |scan| (1.0, What::Key(c(scan), None), Face::Char);
    let word = |w, code, t| (w, What::Key(code, None), Face::Text(t));
    let md = |w, m, t| (w, What::Mod(m), Face::Text(t));
    let alt = |w, code, face, with: Code, name| (w, What::Key(code, Some((with, name))), face);

    row(0.1, 0.0, HEAD, vec![(1.4, What::App, Face::Text("GoPad")), (1.0, What::Emoji, Face::Icon(Icon::Emoji))]);
    row(WIDTH - 2.1, 0.0, HEAD, vec![(1.0, What::Dock, Face::Icon(Icon::Dock)), (1.0, What::Close, Face::Icon(Icon::Close))]);

    const F: [(u16, &str); 12] = [(0x3B, "F1"), (0x3C, "F2"), (0x3D, "F3"), (0x3E, "F4"), (0x3F, "F5"), (0x40, "F6"),
        (0x41, "F7"), (0x42, "F8"), (0x43, "F9"), (0x44, "F10"), (0x57, "F11"), (0x58, "F12")];
    let mut r = vec![word(1.0, c(0x01), "Esc"), ch(0x29)];
    r.extend(F.iter().enumerate().map(|(i, f)| alt(1.0, c(0x02 + i as u16), Face::Char, c(f.0), f.1)));
    r.push((1.4, What::Key(c(0x0E), None), Face::Icon(Icon::Back)));
    let y = HEAD;
    row(0.0, y, DIGITS, r);

    let y = y + DIGITS;
    let mut r = vec![word(1.35, c(0x0F), "Tab")];
    r.extend((0x10..=0x1B).map(ch));
    r.last_mut().unwrap().0 = 1.4;
    row(0.0, y, 1.0, r);
    row(WIDTH - 1.65, y, 2.0, vec![word(1.65, c(0x1C), "Enter")]);

    let mut r = vec![word(1.75, c(0x3A), "Caps")];
    r.extend((0x1E..=0x28).map(ch));
    r.push(ch(0x2B));
    row(0.0, y + 1.0, 1.0, r);

    let mut r = vec![md(1.4, Mod::Shift, "Shift"), ch(0x56)];
    r.extend((0x2C..=0x35).map(ch));
    r.push(alt(1.0, x(0x48), Face::Icon(Icon::Up), x(0x49), "PgUp"));
    r.push(md(1.0, Mod::Shift, "Shift"));
    r.push(alt(1.0, x(0x53), Face::Text("Del"), x(0x52), "Ins"));
    row(0.0, y + 2.0, 1.0, r);

    row(0.0, y + 3.0, 1.0, vec![
        md(1.0, Mod::Ctrl, "Ctrl"), md(1.0, Mod::Fn, "Fn"), (1.0, What::Mod(Mod::Win), Face::Icon(Icon::Win)),
        md(1.0, Mod::Alt, "Alt"), word(5.4, c(0x39), ""), md(1.0, Mod::AltGr, "AltGr"), md(1.0, Mod::Ctrl, "Ctrl"),
        alt(1.0, x(0x4B), Face::Icon(Icon::Left), x(0x47), "Home"),
        alt(1.0, x(0x50), Face::Icon(Icon::Down), x(0x51), "PgDn"),
        alt(1.0, x(0x4D), Face::Icon(Icon::Right), x(0x4F), "End"),
        (1.0, What::Lang, Face::Lang),
    ]);
    out
}

/// Найближча клавіша: дотик у щілину між ними теж рахується.
pub fn hit(cells: &[Cell], x: f32, y: f32) -> Option<usize> {
    cells.iter().position(|c| x >= c.x && x < c.x + c.w && y >= c.y && y < c.y + c.h)
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Latch { #[default] Off, Once, Locked }

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Do { Down(Code), Up(Code), Lang, App, Emoji, Dock, Close }

struct Press { id: u32, cell: usize, what: What, code: Option<Code>, used: bool }

/// Модифікатори не лишаються затиснутими в системі: їх надсилаємо навколо кожної клавіші.
#[derive(Default)]
pub struct Osk { latches: [Latch; MODS], presses: Vec<Press> }

impl Osk {
    pub fn latch(&self, m: Mod) -> Latch { self.latches[m as usize] }
    pub fn on(&self, m: Mod) -> bool { self.latch(m) != Latch::Off }
    pub fn pressed(&self, cell: usize) -> bool { self.presses.iter().any(|p| p.cell == cell) }

    pub fn press(&mut self, id: u32, cell: usize, what: What) -> Vec<Do> {
        let mut out = self.release(id);
        let mut code = None;
        match what {
            What::Key(plain, with_fn) => {
                let k = with_fn.filter(|_| self.on(Mod::Fn)).map_or(plain, |f| f.0);
                code = Some(k);
                out.extend(self.stroke(k));
                self.spend();
            }
            What::Mod(m) => {
                let l = &mut self.latches[m as usize];
                *l = match *l { Latch::Off => Latch::Once, Latch::Once => Latch::Locked, Latch::Locked => Latch::Off };
                // Другий дотик до Win – це сама клавіша Win, тобто меню «Пуск».
                if m == Mod::Win && *l == Latch::Locked {
                    *l = Latch::Off;
                    out.extend([Do::Down(x(0x5B)), Do::Up(x(0x5B))]);
                }
            }
            _ => {}
        }
        self.presses.push(Press { id, cell, what, code, used: false });
        out
    }

    /// Повтор останньої клавіші, поки її тримають.
    pub fn repeat(&self) -> Vec<Do> {
        self.presses.last().and_then(|p| p.code).map_or(vec![], |k| self.stroke(k))
    }

    pub fn release(&mut self, id: u32) -> Vec<Do> {
        let Some(i) = self.presses.iter().position(|p| p.id == id) else { return vec![] };
        let p = self.presses.remove(i);
        match p.what {
            What::Key(..) => p.code.map(Do::Up).into_iter().collect(),
            // Shift тримали пальцем, як на звичайній клавіатурі, – відпустили й він вимкнувся.
            What::Mod(m) => { if p.used { self.latches[m as usize] = Latch::Off; } vec![] }
            What::Lang => vec![Do::Lang],
            What::App => vec![Do::App],
            What::Emoji => vec![Do::Emoji],
            What::Dock => vec![Do::Dock],
            What::Close => vec![Do::Close],
        }
    }

    /// Клавіатуру ховають: нічого не має лишитися натиснутим.
    pub fn reset(&mut self) -> Vec<Do> {
        self.latches = Default::default();
        self.presses.drain(..).filter_map(|p| p.code.map(Do::Up)).collect()
    }

    fn stroke(&self, k: Code) -> Vec<Do> {
        let mut m = vec![];
        if self.on(Mod::Win) { m.push(x(0x5B)); }
        if self.on(Mod::Ctrl) || self.on(Mod::AltGr) { m.push(c(0x1D)); }
        if self.on(Mod::Alt) { m.push(c(0x38)); }
        if self.on(Mod::AltGr) { m.push(x(0x38)); }
        if self.on(Mod::Shift) { m.push(c(0x2A)); }
        m.iter().map(|k| Do::Down(*k)).chain([Do::Down(k)]).chain(m.iter().rev().map(|k| Do::Up(*k))).collect()
    }

    fn spend(&mut self) {
        for i in 0..MODS {
            let held = self.presses.iter_mut().find(|p| matches!(p.what, What::Mod(m) if m as usize == i));
            if let Some(p) = held { p.used = true; }
            else if self.latches[i] == Latch::Once { self.latches[i] = Latch::Off; }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: What = What::Key(c(0x1E), None);
    const SHIFT: What = What::Mod(Mod::Shift);
    fn shifted(d: &[Do]) -> bool { d.contains(&Do::Down(c(0x2A))) }

    #[test]
    fn keys_fill_the_board_without_overlaps() {
        let l = layout();
        for y in [0.7, 1.5, 2.5, 3.5, 4.5] {
            let mut at = 0.05;
            while at < WIDTH {
                let n = l.iter().filter(|c| at >= c.x && at < c.x + c.w && y >= c.y && y < c.y + c.h).count();
                assert_eq!(n, 1, "x={at} y={y}");
                at += 0.1;
            }
        }
        for c in &l { assert!(c.x + c.w <= WIDTH + 0.01 && c.y + c.h <= HEIGHT + 0.01); }
    }

    #[test]
    fn every_press_is_released() {
        let l = layout();
        let mut o = Osk::default();
        let mut down: Vec<Code> = vec![];
        let mut run = |d: Vec<Do>| for e in d { match e {
            Do::Down(k) => if !down.contains(&k) { down.push(k) },
            Do::Up(k) => down.retain(|x| *x != k),
            _ => {}
        } };
        for (i, c) in l.iter().enumerate() { run(o.press(i as u32 % 3, i, c.what)); run(o.repeat()); }
        run(o.reset());
        assert!(down.is_empty(), "{down:?}");
    }

    #[test]
    fn shift_works_once_locked_or_held() {
        let mut o = Osk::default();
        o.press(1, 0, SHIFT); o.release(1);
        assert!(shifted(&o.press(1, 1, A)));
        o.release(1);
        assert!(!shifted(&o.press(1, 1, A)));
        o.release(1);
        for _ in 0..2 { o.press(1, 0, SHIFT); o.release(1); }
        for _ in 0..3 { assert!(shifted(&o.press(1, 1, A))); o.release(1); }
        o.press(1, 0, SHIFT); o.release(1);
        assert_eq!(o.latch(Mod::Shift), Latch::Off);
        // Палець на Shift, другий друкує.
        o.press(1, 0, SHIFT);
        for _ in 0..3 { assert!(shifted(&o.press(2, 1, A))); o.release(2); }
        o.release(1);
        assert!(!shifted(&o.press(2, 1, A)));
    }

    #[test]
    fn fn_gives_f_keys_and_release_matches_press() {
        let l = layout();
        let one = l.iter().position(|k| matches!(k.what, What::Key(Code { scan: 2, .. }, _))).unwrap();
        let mut o = Osk::default();
        o.press(1, 0, What::Mod(Mod::Fn)); o.release(1);
        assert_eq!(o.press(1, one, l[one].what), [Do::Down(c(0x3B))]);
        assert_eq!(o.release(1), [Do::Up(c(0x3B))]);
        assert_eq!(o.press(1, one, l[one].what), [Do::Down(c(0x02))]);
    }

    #[test]
    fn double_win_opens_start() {
        let mut o = Osk::default();
        assert!(o.press(1, 0, What::Mod(Mod::Win)).is_empty());
        o.release(1);
        assert_eq!(o.press(1, 0, What::Mod(Mod::Win)).len(), 2);
        assert!(!o.on(Mod::Win));
    }
}
