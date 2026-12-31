//! Клавіші: назва, скан-код (його читають ігри) і віртуальний код (для мультимедіа).

pub struct Key {
    pub name: &'static str,
    pub scan: u16,
    pub ext: bool,
    pub vk: u16,
    /// Ширина на екранній клавіатурі, 1.0 – звичайна.
    pub width: f32,
}

const fn k(name: &'static str, scan: u16, width: f32) -> Key {
    Key { name, scan, ext: false, vk: 0, width }
}
const fn e(name: &'static str, scan: u16, width: f32) -> Key {
    Key { name, scan, ext: true, vk: 0, width }
}
const fn m(name: &'static str, vk: u16) -> Key {
    Key { name, scan: 0, ext: true, vk, width: 1.0 }
}

pub const ROWS: [&[Key]; 6] = [
    &[k("Esc", 0x01, 1.0), k("F1", 0x3B, 1.0), k("F2", 0x3C, 1.0), k("F3", 0x3D, 1.0), k("F4", 0x3E, 1.0),
      k("F5", 0x3F, 1.0), k("F6", 0x40, 1.0), k("F7", 0x41, 1.0), k("F8", 0x42, 1.0), k("F9", 0x43, 1.0),
      k("F10", 0x44, 1.0), k("F11", 0x57, 1.0), k("F12", 0x58, 1.0), e("PrtSc", 0x37, 1.0), e("Del", 0x53, 1.0)],
    &[k("`", 0x29, 1.0), k("1", 0x02, 1.0), k("2", 0x03, 1.0), k("3", 0x04, 1.0), k("4", 0x05, 1.0),
      k("5", 0x06, 1.0), k("6", 0x07, 1.0), k("7", 0x08, 1.0), k("8", 0x09, 1.0), k("9", 0x0A, 1.0),
      k("0", 0x0B, 1.0), k("-", 0x0C, 1.0), k("=", 0x0D, 1.0), k("Backspace", 0x0E, 2.0)],
    &[k("Tab", 0x0F, 1.5), k("Q", 0x10, 1.0), k("W", 0x11, 1.0), k("E", 0x12, 1.0), k("R", 0x13, 1.0),
      k("T", 0x14, 1.0), k("Y", 0x15, 1.0), k("U", 0x16, 1.0), k("I", 0x17, 1.0), k("O", 0x18, 1.0),
      k("P", 0x19, 1.0), k("[", 0x1A, 1.0), k("]", 0x1B, 1.0), k("\\", 0x2B, 1.5)],
    &[k("Caps", 0x3A, 1.75), k("A", 0x1E, 1.0), k("S", 0x1F, 1.0), k("D", 0x20, 1.0), k("F", 0x21, 1.0),
      k("G", 0x22, 1.0), k("H", 0x23, 1.0), k("J", 0x24, 1.0), k("K", 0x25, 1.0), k("L", 0x26, 1.0),
      k(";", 0x27, 1.0), k("'", 0x28, 1.0), k("Enter", 0x1C, 2.25)],
    &[k("Shift", 0x2A, 2.0), k("Z", 0x2C, 1.0), k("X", 0x2D, 1.0), k("C", 0x2E, 1.0), k("V", 0x2F, 1.0),
      k("B", 0x30, 1.0), k("N", 0x31, 1.0), k("M", 0x32, 1.0), k(",", 0x33, 1.0), k(".", 0x34, 1.0),
      k("/", 0x35, 1.0), e("Home", 0x47, 1.0), e("Вгору", 0x48, 1.0), e("End", 0x4F, 1.0)],
    &[k("Ctrl", 0x1D, 1.5), e("Win", 0x5B, 1.25), k("Alt", 0x38, 1.25), k("Space", 0x39, 5.0),
      e("Ins", 0x52, 1.0), e("PgUp", 0x49, 1.0), e("PgDn", 0x51, 1.0), e("Вліво", 0x4B, 1.0), e("Вниз", 0x50, 1.0),
      e("Вправо", 0x4D, 1.0)],
];

/// Права половина клавіатури, цифровий блок і мультимедіа.
pub const EXTRA: &[Key] = &[
    k("Правий Shift", 0x36, 1.0), e("Правий Ctrl", 0x1D, 1.0), e("Правий Alt", 0x38, 1.0),
    k("Num 0", 0x52, 1.0), k("Num 1", 0x4F, 1.0), k("Num 2", 0x50, 1.0), k("Num 3", 0x51, 1.0),
    k("Num 4", 0x4B, 1.0), k("Num 5", 0x4C, 1.0), k("Num 6", 0x4D, 1.0), k("Num 7", 0x47, 1.0),
    k("Num 8", 0x48, 1.0), k("Num 9", 0x49, 1.0), k("Num +", 0x4E, 1.0), k("Num -", 0x4A, 1.0),
    k("Num *", 0x37, 1.0), e("Num /", 0x35, 1.0), e("Num Enter", 0x1C, 1.0),
    m("Гучність +", 0xAF), m("Гучність -", 0xAE), m("Без звуку", 0xAD),
    m("Пауза/Грати", 0xB3), m("Наступний трек", 0xB0), m("Попередній трек", 0xB1),
];

/// Готові сполучення для швидкого вибору.
pub const SHORTCUTS: &[(&str, &[&str])] = &[
    ("Перемкнути вікно", &["Alt", "Tab"]), ("Закрити вікно", &["Alt", "F4"]),
    ("Робочий стіл", &["Win", "D"]), ("Копіювати", &["Ctrl", "C"]), ("Вставити", &["Ctrl", "V"]),
    ("Скасувати", &["Ctrl", "Z"]), ("Знімок екрана", &["Win", "PrtSc"]),
    ("Ділянка екрана", &["Win", "Shift", "S"]), ("Game Bar", &["Win", "G"]),
    ("Диспетчер завдань", &["Ctrl", "Shift", "Esc"]), ("Клавіатура Windows", &["Win", "Ctrl", "O"]),
    ("Змінити мову", &["Win", "Space"]), ("Повний екран", &["Alt", "Enter"]),
];

/// Готові команди: назва, що запустити, параметри.
pub const READY: [(&str, &str, &str); 9] = [
    ("Провідник", "explorer.exe", ""), ("Параметри", "ms-settings:", ""), ("Калькулятор", "calc.exe", ""),
    ("Блокнот", "notepad.exe", ""), ("Steam", "steam://open/bigpicture", ""), ("Браузер", "https://www.google.com", ""),
    ("Bluetooth", "ms-settings:bluetooth", ""), ("Гучність програм", "ms-settings:apps-volume", ""),
    ("Вимкнути приставку", "shutdown.exe", "/s /t 0"),
];

pub fn all() -> impl Iterator<Item = &'static Key> {
    ROWS.iter().flat_map(|r| r.iter()).chain(EXTRA)
}

pub fn find(name: &str) -> Option<&'static Key> {
    all().find(|k| k.name == name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn names_and_codes_are_unique() {
        let (mut names, mut codes) = (HashSet::new(), HashSet::new());
        for k in all() {
            assert!(names.insert(k.name), "повтор {}", k.name);
            assert!(codes.insert((k.scan, k.ext, k.vk)), "повтор коду {}", k.name);
        }
        for (_, keys) in SHORTCUTS { for k in *keys { assert!(find(k).is_some(), "{k}"); } }
    }
}
