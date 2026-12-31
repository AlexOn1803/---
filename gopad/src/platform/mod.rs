//! Усе, що залежить від системи. На Linux – заглушка, щоб перевіряти екран і тести.

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;

#[cfg(not(windows))]
mod stub;
#[cfg(not(windows))]
pub use stub::*;

/// Чиє вікно зараз на передньому плані.
#[derive(Clone, Debug, PartialEq)]
pub enum Foreground { Own, Other(String), Unknown }

/// Стан драйверів для повної заміни геймпада.
#[derive(Clone, Copy, Default, PartialEq)]
pub struct Drivers {
    pub vigem: bool,
    pub hidhide: bool,
}

/// Що бачить програма: для екрана «Перевірка».
#[derive(Clone, Default)]
pub struct Diag {
    pub xinput: Option<(u32, u16, u16)>,
    pub raw_open: bool,
    pub raw_report: Vec<u8>,
    pub devices: Vec<String>,
}
