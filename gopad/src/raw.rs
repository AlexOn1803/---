//! Службовий звіт контролера Legion Go S (USB 1A86:E310/E311, інтерфейс 6, сторінка FFA0).
//! Розкладку бітів звірено з відкритим драйвером Handheld Daemon (hhd, slim/const.py).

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
