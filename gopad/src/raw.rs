//! Службовий звіт контролера Legion Go S (USB 1A86:E310/E311, інтерфейс 6, сторінка FFA0).
//! Розкладку бітів звірено з відкритим драйвером Handheld Daemon (hhd, slim/const.py).

use crate::engine::Input;
use crate::model::Btn;

pub const VID: u16 = 0x1A86;
pub const PIDS: [u16; 2] = [0xE310, 0xE311];
pub const USAGE_PAGE: u16 = 0xFFA0;
pub const INTERFACE: i32 = 6;
/// Інтерфейс налаштувань: підсвітка, сенсорна панель, сон.
pub const CONFIG_INTERFACE: i32 = 3;

const MAP: [(usize, u8, Btn); 20] = [
    (0, 0x01, Btn::LegionL), (0, 0x02, Btn::LegionR), (0, 0x04, Btn::L3), (0, 0x08, Btn::R3),
    (0, 0x10, Btn::Up), (0, 0x20, Btn::Down), (0, 0x40, Btn::Left), (0, 0x80, Btn::Right),
    (1, 0x01, Btn::A), (1, 0x02, Btn::B), (1, 0x04, Btn::X), (1, 0x08, Btn::Y),
    (1, 0x10, Btn::LB), (1, 0x20, Btn::LT), (1, 0x40, Btn::RB), (1, 0x80, Btn::RT),
    (2, 0x01, Btn::Y1), (2, 0x02, Btn::Y2), (2, 0x40, Btn::View), (2, 0x80, Btn::Menu),
];

pub fn buttons(report: &[u8]) -> Option<u32> {
    if report.len() < 32 { return None; }
    Some(MAP.iter().filter(|(byte, bit, _)| report[*byte] & bit != 0).fold(0, |m, (.., b)| m | b.bit()))
}

/// Повний стан геймпада зі службового каналу. Він доступний і тоді, коли XInput нічого не бачить,
/// бо справжній геймпад сховано. Байти 4–7 – стіки, 12–13 – курки (InputPlumber, hhd). Джерела
/// розходяться в тому, де в стіків нуль і який курок перший, тож це визначаємо з самих даних.
#[derive(Clone, Copy)]
pub struct Decoder {
    /// Спокій стіка – 128, а не 0.
    centered: bool,
    /// Байт 12 – правий курок, а не лівий.
    swapped: bool,
    /// Вісь Y у звіті росте вгору, а не вниз.
    y_up: bool,
    /// Скільки разів поспіль XInput показав протилежний напрямок.
    doubt: u8,
}

impl Default for Decoder {
    /// Напрямок Y перевірено на приставці: вгору – більше.
    fn default() -> Self { Decoder { centered: false, swapped: false, y_up: true, doubt: 0 } }
}

impl Decoder {
    pub fn read(&mut self, report: &[u8]) -> Option<Input> {
        let buttons = buttons(report)?;
        let sticks = [report[4], report[5], report[6], report[7]];
        // Обидва стіки водночас не бувають у крайньому куті, тож ці два випадки не сплутати.
        if sticks.iter().all(|v| (*v as i8).unsigned_abs() < 24) { self.centered = false; }
        if sticks.iter().all(|v| v.abs_diff(128) < 24) { self.centered = true; }
        let axis = |v: u8| {
            let v = if self.centered { v as i32 - 128 } else { v as i8 as i32 };
            (v as f32 / 127.0).clamp(-1.0, 1.0)
        };
        let y = |v: u8| if self.y_up { axis(v) } else { -axis(v) };

        let (a, b) = (report[12], report[13]);
        let (l, r) = (buttons & Btn::LT.bit() != 0, buttons & Btn::RT.bit() != 0);
        if l != r && a.abs_diff(b) > 100 { self.swapped = (a > b) != l; }
        let (lt, rt) = if self.swapped { (b, a) } else { (a, b) };
        let trigger = |v: u8, on: bool| if on && a == 0 && b == 0 { 1.0 } else { v as f32 / 255.0 };
        Some(Input {
            buttons, lx: axis(sticks[0]), ly: y(sticks[1]), rx: axis(sticks[2]), ry: y(sticks[3]),
            lt: trigger(lt, l), rt: trigger(rt, r), ..Default::default()
        })
    }

    /// Поки геймпад видно і через XInput, звіряємо напрямок «вгору».
    pub fn learn(&mut self, raw: &Input, x: &Input) {
        for (r, x) in [(raw.ly, x.ly), (raw.ry, x.ry)] {
            if r.abs() > 0.6 && x.abs() > 0.6 {
                // Канали трохи відстають один від одного, тож швидкий ривок стіка ще нічого не доводить.
                self.doubt = if r * x < 0.0 { self.doubt + 1 } else { 0 };
                if self.doubt >= 40 { (self.y_up, self.doubt) = (!self.y_up, 0); }
                return;
            }
        }
    }
}

/// Той самий геймпад двома каналами: перемагає сильніше відхилення.
pub fn merge(a: Input, b: Input) -> Input {
    let far = |a: f32, b: f32| if b.abs() > a.abs() { b } else { a };
    Input {
        buttons: a.buttons | b.buttons,
        lx: far(a.lx, b.lx), ly: far(a.ly, b.ly), rx: far(a.rx, b.rx), ry: far(a.ry, b.ry),
        lt: a.lt.max(b.lt), rt: a.rt.max(b.rt), gyro: a.gyro,
    }
}

/// Оберти в градусах за секунду: праворуч і вгору. Байти 20 і 24, напрямки однакові
/// в Handheld Daemon і Handheld Companion. Масштаб у них різний (1000 і 2000 °/с на весь діапазон), беремо менший:
/// решту людина підбирає чутливістю.
pub fn gyro(report: &[u8]) -> Option<[f32; 2]> {
    if report.len() < 32 { return None; }
    let v = |i: usize| i16::from_le_bytes([report[i], report[i + 1]]) as f32 * 0.0305;
    Some([v(24), -v(20)])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_sticks_and_triggers_in_either_encoding() {
        let mut d = Decoder::default();
        let mut r = [0u8; 32];
        assert_eq!(d.read(&r), Some(Input::default()));
        (r[4], r[5], r[7]) = (127, 127, 0x81); // лівий праворуч і вгору, правий униз
        let i = d.read(&r).unwrap();
        assert_eq!((i.lx, i.ly, i.rx, i.ry), (1.0, 1.0, 0.0, -1.0));

        r[4..8].copy_from_slice(&[128; 4]);
        assert_eq!(d.read(&r).unwrap().lx, 0.0);
        (r[4], r[5]) = (255, 255);
        let i = d.read(&r).unwrap();
        assert_eq!((i.lx, i.ly, i.rx), (1.0, 1.0, 0.0));

        (r[1], r[12]) = (0x20, 255);
        assert_eq!(d.read(&r).map(|i| (i.lt, i.rt)), Some((1.0, 0.0)));
        (r[1], r[12]) = (0x80, 255);
        assert_eq!(d.read(&r).map(|i| (i.lt, i.rt)), Some((0.0, 1.0)));
        (r[1], r[12]) = (0x20, 0);
        assert_eq!(d.read(&r).map(|i| (i.lt, i.rt)), Some((1.0, 0.0)));
        assert_eq!(d.read(&r[..8]), None);
    }

    #[test]
    fn learns_which_way_is_up() {
        let mut d = Decoder::default();
        let mut r = [0u8; 32];
        r[5] = 127;
        let raw = d.read(&r).unwrap();
        let down = Input { ly: -1.0, ..Default::default() };
        assert_eq!(raw.ly, 1.0);
        for _ in 0..39 { d.learn(&raw, &down); }
        assert_eq!(d.read(&r).unwrap().ly, 1.0);
        d.learn(&raw, &down);
        assert_eq!(d.read(&r).unwrap().ly, -1.0);
        let m = merge(Input { lx: -0.9, ly: -1.0, ..raw }, Input { lx: 0.1, lt: 0.5, buttons: 1, ..Default::default() });
        assert_eq!((m.lx, m.ly, m.lt, m.buttons), (-0.9, -1.0, 0.5, 1));
    }

    #[test]
    fn parses_extra_buttons() {
        let mut r = [0u8; 64];
        assert_eq!(buttons(&r), Some(0));
        (r[0], r[1], r[2]) = (0x01, 0x01, 0x82);
        assert_eq!(buttons(&r), Some(Btn::LegionL.bit() | Btn::A.bit() | Btn::Y2.bit() | Btn::Menu.bit()));
        assert_eq!(buttons(&r[..8]), None);
        assert_eq!(buttons(&[0xFF; 64]).unwrap().count_ones(), 20);
        (r[20], r[21], r[24], r[25]) = (0x18, 0xFC, 0xE8, 0x03); // -1000 і 1000
        assert_eq!(gyro(&r), Some([30.5, 30.5]));
    }
}
