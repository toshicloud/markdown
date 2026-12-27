//! The built-in palettes by name, with the backgrounds their contrast is checked against.

use crate::types::{Color, Palette};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Preset {
    Dark,
    Light,
    HighContrast,
    Ansi16,
}

impl Preset {
    /// The terminal background the palette is calibrated against.
    pub(crate) const fn bg(self) -> Color {
        match self {
            Preset::Dark => Color::Rgb(0x1e, 0x1e, 0x2e),
            Preset::Light => Color::Rgb(0xef, 0xf1, 0xf5),
            Preset::HighContrast => Color::Rgb(0x00, 0x00, 0x00),
            Preset::Ansi16 => Color::Default,
        }
    }

    /// The background a host may draw code on.
    pub(crate) const fn code_bg(self) -> Color {
        match self {
            Preset::Dark => Color::Rgb(0x11, 0x11, 0x1b),
            Preset::Light => Color::Rgb(0xe6, 0xe9, 0xef),
            Preset::HighContrast => Color::Rgb(0x05, 0x05, 0x05),
            Preset::Ansi16 => Color::Black,
        }
    }
}

pub(crate) const fn palette_for(preset: Preset) -> Palette {
    match preset {
        Preset::Dark => Palette::dark(),
        Preset::Light => Palette::light(),
        Preset::HighContrast => Palette::high_contrast(),
        Preset::Ansi16 => Palette::ansi16(),
    }
}
