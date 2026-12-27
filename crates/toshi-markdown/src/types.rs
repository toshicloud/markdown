//! Styled text primitives: colors, spans, lines, palettes and terminal-width helpers.

use std::borrow::Cow;

use toshi_text_sanitize::{
    Breaks, is_disallowed_control_or_invisible as is_unsafe_terminal_char, sanitize_with,
};
use unicode_width::UnicodeWidthChar;

pub use toshi_text_sanitize::sanitize_terminal_text;

/// WCAG 2.x relative luminance cutoff separating dark backgrounds from light backgrounds.
const LUMINANCE_LIGHT_THRESHOLD: f64 = 0.179;

/// A terminal color.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Color {
    /// The terminal's own default.
    #[default]
    Default,
    /// Dim grey (bright black).
    Grey,
    /// ANSI red.
    Red,
    /// ANSI green.
    Green,
    /// ANSI yellow.
    Yellow,
    /// ANSI blue.
    Blue,
    /// ANSI magenta.
    Magenta,
    /// ANSI cyan.
    Cyan,
    /// ANSI black.
    Black,
    /// ANSI white.
    White,
    /// 256-color indexed palette entry.
    Indexed(u8),
    /// 24-bit truecolor RGB.
    Rgb(u8, u8, u8),
}

/// How a run of text is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Style {
    /// The text color.
    pub fg: Color,
    /// The background color.
    pub bg: Color,
    /// Optional underline color.
    pub underline_color: Option<Color>,
    /// Bold.
    pub bold: bool,
    /// Dim (faint).
    pub dim: bool,
    /// Italic.
    pub italic: bool,
    /// Underlined.
    pub underline: bool,
    /// Struck through.
    pub strikethrough: bool,
    /// Foreground and background swapped.
    pub reverse: bool,
}

impl Style {
    /// The default style with a text color.
    #[must_use]
    pub fn fg(color: Color) -> Style {
        Style {
            fg: color,
            ..Style::default()
        }
    }

    /// This style with a background color.
    #[must_use]
    pub fn bg(self, color: Color) -> Style {
        Style { bg: color, ..self }
    }

    /// This style with an underline color.
    #[must_use]
    pub fn underline_color(self, color: Color) -> Style {
        Style {
            underline_color: Some(color),
            ..self
        }
    }

    /// This style, bold.
    #[must_use]
    pub fn bold(self) -> Style {
        Style { bold: true, ..self }
    }

    /// This style, dim.
    #[must_use]
    pub fn dim(self) -> Style {
        Style { dim: true, ..self }
    }

    /// This style, italic.
    #[must_use]
    pub fn italic(self) -> Style {
        Style {
            italic: true,
            ..self
        }
    }

    /// This style, underlined.
    #[must_use]
    pub fn underline(self) -> Style {
        Style {
            underline: true,
            ..self
        }
    }

    /// This style, struck through.
    #[must_use]
    pub fn strikethrough(self) -> Style {
        Style {
            strikethrough: true,
            ..self
        }
    }

    /// This style, reversed.
    #[must_use]
    pub fn reverse(self) -> Style {
        Style {
            reverse: true,
            ..self
        }
    }
}

/// Text in one style.
///
/// The constructors and `push_*` methods strip terminal escape sequences, control characters and
/// bidirectional overrides. Tabs are kept, so a code renderer can expand them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Span {
    /// The text, on one line.
    pub text: Cow<'static, str>,
    /// Its style.
    pub style: Style,
}

impl Span {
    /// A span copying `text`, stripping unsafe characters.
    #[must_use]
    pub fn new(text: &str, style: Style) -> Span {
        Span {
            text: Cow::Owned(sanitize_with(text, Breaks::KeepTab).into_owned()),
            style,
        }
    }

    /// A span borrowing a static string slice without allocating when it is clean.
    #[must_use]
    pub fn borrowed(text: &'static str, style: Style) -> Span {
        Span {
            text: sanitize_with(text, Breaks::KeepTab),
            style,
        }
    }

    /// A span taking ownership of an already-allocated `String`, stripping unsafe characters.
    #[must_use]
    pub fn owned(text: String, style: Style) -> Span {
        let cleaned = match sanitize_with(&text, Breaks::KeepTab) {
            Cow::Borrowed(_) => None,
            Cow::Owned(cleaned) => Some(cleaned),
        };
        Span {
            text: Cow::Owned(cleaned.unwrap_or(text)),
            style,
        }
    }

    /// Append a character, ignoring an unsafe one.
    pub fn push_char(&mut self, c: char) {
        if c == '\t' || !is_unsafe_terminal_char(c) {
            self.text.to_mut().push(c);
        }
    }

    /// Append `text`, stripping unsafe characters.
    pub fn push_str(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        let clean = sanitize_with(text, Breaks::KeepTab);
        if !clean.is_empty() {
            self.text.to_mut().push_str(&clean);
        }
    }
}

/// One line of spans.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Line(pub Vec<Span>);

impl Line {
    /// A line of plain text.
    #[must_use]
    pub fn plain(text: &str) -> Line {
        Line(vec![Span::new(text, Style::default())])
    }

    /// A line of static plain text without allocating the string.
    #[must_use]
    pub fn borrowed_plain(text: &'static str) -> Line {
        Line(vec![Span::borrowed(text, Style::default())])
    }

    /// A line of text in one style.
    #[must_use]
    pub fn styled(text: &str, style: Style) -> Line {
        Line(vec![Span::new(text, style)])
    }

    /// A line of owned text in one style without cloning the string.
    #[must_use]
    pub fn owned_styled(text: String, style: Style) -> Line {
        Line(vec![Span::owned(text, style)])
    }

    /// Its text without styles.
    #[must_use]
    pub fn text(&self) -> String {
        self.0.iter().map(|s| s.text.as_ref()).collect()
    }

    /// How many columns it takes.
    #[must_use]
    pub fn width(&self) -> usize {
        self.0.iter().map(|s| str_width(&s.text)).sum()
    }
}

/// The kind of terminal background and color depth a [`Palette`] targets.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PaletteKind {
    /// Truecolor on a dark background.
    #[default]
    Dark,
    /// Truecolor on a light background.
    Light,
    /// Portable 16-color ANSI slots, with no 24-bit RGB escapes.
    Ansi16,
}

/// The colors [`render_with_palette`](crate::render_with_palette) draws with.
///
/// The `light_*` fields replace the generic ANSI foregrounds on a light background, where the
/// terminal's bright slots would vanish; see [`Palette::light_safe_fg`]. On other kinds they hold the
/// palette's matching semantic colors and are not applied.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Palette {
    /// The background and color depth this palette targets.
    pub kind: PaletteKind,
    /// Foreground of inline code spans and list markers.
    pub inline_code_fg: Color,
    /// Background of inline code spans.
    pub inline_code_bg: Color,
    /// Foreground of underlined links, bare URLs and backticked paths.
    pub link_fg: Color,
    /// Foreground of headings at every level.
    pub heading_fg: Color,
    /// Stands in for [`Color::Green`] on a light background.
    pub light_green: Color,
    /// Stands in for [`Color::Cyan`] on a light background.
    pub light_cyan: Color,
    /// Stands in for [`Color::Blue`] on a light background.
    pub light_blue: Color,
    /// Stands in for [`Color::Red`] on a light background.
    pub light_red: Color,
    /// Stands in for [`Color::Yellow`] on a light background.
    pub light_yellow: Color,
    /// Stands in for [`Color::Magenta`] on a light background.
    pub light_magenta: Color,
    /// Stands in for [`Color::Grey`] on a light background.
    pub light_grey: Color,
}

impl Default for Palette {
    fn default() -> Self {
        Self::dark()
    }
}

impl Palette {
    /// Truecolor palette for dark backgrounds, calibrated against `#1e1e2e`.
    #[must_use]
    pub const fn dark() -> Self {
        Self {
            kind: PaletteKind::Dark,
            inline_code_fg: Color::Rgb(0xa6, 0xad, 0xc8),
            inline_code_bg: Color::Default,
            link_fg: Color::Rgb(0xa6, 0xad, 0xc8),
            heading_fg: Color::Rgb(0x54, 0xaa, 0xfa),
            light_green: Color::Rgb(0xa6, 0xe3, 0xa1),
            light_cyan: Color::Rgb(0x89, 0xdc, 0xeb),
            light_blue: Color::Rgb(0x89, 0xb4, 0xfa),
            light_red: Color::Rgb(0xf3, 0x8b, 0xa8),
            light_yellow: Color::Rgb(0xf9, 0xe2, 0xaf),
            light_magenta: Color::Rgb(0xcb, 0xa6, 0xf7),
            light_grey: Color::Rgb(0x6c, 0x70, 0x86),
        }
    }

    /// Truecolor palette for light backgrounds, calibrated against `#eff1f5`.
    #[must_use]
    pub const fn light() -> Self {
        Self {
            kind: PaletteKind::Light,
            inline_code_fg: Color::Rgb(0x5c, 0x5f, 0x77),
            inline_code_bg: Color::Default,
            link_fg: Color::Rgb(0x5c, 0x5f, 0x77),
            heading_fg: Color::Rgb(0x0b, 0x61, 0xb8),
            light_green: Color::Rgb(0x1b, 0x7f, 0x37),
            light_cyan: Color::Rgb(0x04, 0x78, 0x8c),
            light_blue: Color::Rgb(0x1e, 0x66, 0xf5),
            light_red: Color::Rgb(0xd2, 0x0f, 0x39),
            light_yellow: Color::Rgb(0x8a, 0x5a, 0x00),
            light_magenta: Color::Rgb(0x9d, 0x17, 0x99),
            light_grey: Color::Rgb(0x5c, 0x5f, 0x77),
        }
    }

    /// Maximum-contrast truecolor palette for a black background.
    #[must_use]
    pub const fn high_contrast() -> Self {
        Self {
            kind: PaletteKind::Dark,
            inline_code_fg: Color::Rgb(0xa6, 0xad, 0xc8),
            inline_code_bg: Color::Default,
            link_fg: Color::Rgb(0xa6, 0xad, 0xc8),
            heading_fg: Color::Rgb(0x54, 0xaa, 0xfa),
            light_green: Color::Rgb(0x00, 0xff, 0x87),
            light_cyan: Color::Rgb(0x00, 0xe5, 0xff),
            light_blue: Color::Rgb(0x00, 0xff, 0xff),
            light_red: Color::Rgb(0xff, 0x55, 0x77),
            light_yellow: Color::Rgb(0xff, 0xff, 0x00),
            light_magenta: Color::Rgb(0xff, 0x55, 0xff),
            light_grey: Color::Rgb(0xc0, 0xc0, 0xc0),
        }
    }

    /// Portable palette of 16-color ANSI slots, with no 24-bit RGB escapes.
    #[must_use]
    pub const fn ansi16() -> Self {
        Self {
            kind: PaletteKind::Ansi16,
            inline_code_fg: Color::Grey,
            inline_code_bg: Color::Default,
            link_fg: Color::Grey,
            heading_fg: Color::Blue,
            light_green: Color::Green,
            light_cyan: Color::Cyan,
            light_blue: Color::Cyan,
            light_red: Color::Red,
            light_yellow: Color::Yellow,
            light_magenta: Color::Magenta,
            light_grey: Color::Grey,
        }
    }

    /// Whether this palette targets a light background.
    #[must_use]
    pub const fn is_light(&self) -> bool {
        matches!(self.kind, PaletteKind::Light)
    }

    /// Whether this palette keeps to 16-color ANSI slots.
    #[must_use]
    pub const fn is_ansi16(&self) -> bool {
        matches!(self.kind, PaletteKind::Ansi16)
    }

    /// Map a generic ANSI foreground to this palette's calibrated color when the background is
    /// light; any other color, and every color on a dark or 16-color palette, is returned as is.
    #[must_use]
    pub const fn light_safe_fg(&self, color: Color) -> Color {
        if !self.is_light() {
            return color;
        }
        match color {
            Color::Green => self.light_green,
            Color::Cyan => self.light_cyan,
            Color::Blue => self.light_blue,
            Color::Red => self.light_red,
            Color::Yellow => self.light_yellow,
            Color::Magenta => self.light_magenta,
            Color::Grey => self.light_grey,
            other => other,
        }
    }

    /// Adapt every span foreground in `line` whose background is default or light with
    /// [`Self::light_safe_fg`], and every underline color (no-op unless [`Self::is_light`]).
    pub fn adapt_line_colors(&self, line: &mut Line) {
        if !self.is_light() {
            return;
        }
        for span in &mut line.0 {
            let light_bg = match span.style.bg {
                Color::Default => true,
                Color::Rgb(r, g, b) => relative_luminance((r, g, b)) >= LUMINANCE_LIGHT_THRESHOLD,
                _ => false,
            };
            if light_bg {
                span.style.fg = self.light_safe_fg(span.style.fg);
            }
            if let Some(uc) = span.style.underline_color {
                span.style.underline_color = Some(self.light_safe_fg(uc));
            }
        }
    }

    /// Adapt every line in `lines` with [`Self::adapt_line_colors`].
    pub fn adapt_lines_colors(&self, lines: &mut [Line]) {
        if !self.is_light() {
            return;
        }
        for line in lines {
            self.adapt_line_colors(line);
        }
    }
}

/// WCAG 2.x relative luminance in `[0.0, 1.0]` for an 8-bit sRGB triple.
#[must_use]
pub fn relative_luminance(rgb: (u8, u8, u8)) -> f64 {
    fn linearize(channel: u8) -> f64 {
        let s = f64::from(channel) / 255.0;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    }
    0.2126 * linearize(rgb.0) + 0.7152 * linearize(rgb.1) + 0.0722 * linearize(rgb.2)
}

/// WCAG contrast ratio between two sRGB triples (`[1.0, 21.0]`).
#[must_use]
pub fn contrast_ratio(a: (u8, u8, u8), b: (u8, u8, u8)) -> f64 {
    let la = relative_luminance(a);
    let lb = relative_luminance(b);
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// How many columns a character takes: two for a wide one, none for a control, combining or format
/// character (bidirectional overrides and isolates included).
#[must_use]
pub fn char_width(c: char) -> usize {
    if is_unsafe_terminal_char(c) {
        return 0;
    }
    UnicodeWidthChar::width(c).unwrap_or(0)
}

/// How many columns a string takes.
#[must_use]
pub fn str_width(text: &str) -> usize {
    text.chars().map(char_width).sum()
}

/// The longest start of `text` that fits in `width` columns.
#[must_use]
pub fn truncate(text: &str, width: usize) -> String {
    let mut out = String::new();
    let mut used = 0;
    for c in text.chars() {
        let w = char_width(c);
        if used + w > width {
            break;
        }
        used += w;
        out.push(c);
    }
    out
}

/// The longest start of `spans` that fits in `max_width` columns, each span keeping its style.
/// Nothing follows the first span that is cut.
#[must_use]
pub fn clip_spans(spans: Vec<Span>, max_width: usize) -> Vec<Span> {
    let mut room = max_width;
    let mut out = Vec::with_capacity(spans.len());
    for span in spans {
        let kept = truncate(&span.text, room);
        room -= str_width(&kept);
        if kept.len() < span.text.len() {
            if !kept.is_empty() {
                out.push(Span::owned(kept, span.style));
            }
            break;
        }
        out.push(span);
    }
    out
}

/// `line` cut to `max_width` columns ([`clip_spans`]).
#[must_use]
pub fn clip_line(line: Line, max_width: usize) -> Line {
    if line.width() <= max_width {
        line
    } else {
        Line(clip_spans(line.0, max_width))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_palettes::{Preset, palette_for};

    #[test]
    fn spans_strip_escape_sequences_and_keep_tabs() {
        let payload = "x\x1b[31mred\x1b]52;c;ZXZpbA==\x07y";
        assert_eq!(Span::new(payload, Style::default()).text, "xredy");
        assert_eq!(Span::borrowed(payload, Style::default()).text, "xredy");
        assert_eq!(
            Span::owned(payload.to_owned(), Style::default()).text,
            "xredy"
        );
        let mut pushed = Span::new("pre:", Style::default());
        pushed.push_str(payload);
        for c in ['\u{202e}', '\x07', '\t', '!'] {
            pushed.push_char(c);
        }
        assert_eq!(pushed.text, "pre:xredy\t!");

        let tabs = "a\t\x1b[1mb\nc\rd";
        assert_eq!(Span::new(tabs, Style::default()).text, "a\tbcd");
        assert!(matches!(
            Span::borrowed("plain\ttext", Style::default()).text,
            Cow::Borrowed("plain\ttext")
        ));
    }

    #[test]
    fn width_and_clipping_count_columns() {
        assert_eq!(char_width('世'), 2);
        assert_eq!(char_width('\u{202e}'), 0);
        assert_eq!(str_width("a世\u{301}"), 3);
        assert_eq!(truncate("a世b", 2), "a");
        assert_eq!(truncate("a世b", 3), "a世");

        let bold = Style::default().bold();
        let line = Line(vec![
            Span::new("ab", bold),
            Span::new("世界", Style::default()),
        ]);
        assert_eq!(line.width(), 6);
        let clipped = clip_line(line.clone(), 5);
        assert_eq!(clipped.text(), "ab世");
        assert_eq!(clipped.0[0].style, bold);
        assert_eq!(clip_line(line.clone(), 6), line);
        assert!(clip_spans(line.0, 0).is_empty());
    }

    #[test]
    fn contrast_ratio_spans_one_to_twenty_one() {
        assert!((contrast_ratio((0, 0, 0), (255, 255, 255)) - 21.0).abs() < 1e-9);
        assert!((contrast_ratio((9, 9, 9), (9, 9, 9)) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn light_safe_fg_and_adapt_line_colors_protect_light_backgrounds() {
        let light = Palette::light();
        let others = [Palette::dark(), Palette::high_contrast(), Palette::ansi16()];
        assert!(light.is_light());
        assert!(others.iter().all(|p| !p.is_light()));
        assert_eq!(Palette::default(), palette_for(Preset::Dark));

        let Color::Rgb(br, bg, bb) = Preset::Light.bg() else {
            panic!("light bg must be rgb");
        };
        for slot in [
            Color::Green,
            Color::Cyan,
            Color::Blue,
            Color::Red,
            Color::Yellow,
            Color::Magenta,
            Color::Grey,
        ] {
            for other in &others {
                assert_eq!(other.light_safe_fg(slot), slot);
            }
            let adapted = light.light_safe_fg(slot);
            let Color::Rgb(fr, fg, fb) = adapted else {
                panic!("light slot {slot:?} must resolve to rgb, got {adapted:?}");
            };
            let ratio = contrast_ratio((fr, fg, fb), (br, bg, bb));
            assert!(
                ratio >= 4.0,
                "light slot {slot:?} -> {adapted:?}: {ratio:.2}"
            );
        }

        let mut line = Line(vec![
            Span::borrowed("ok", Style::fg(Color::Green)),
            Span::borrowed(
                "surface",
                Style::fg(Color::Cyan)
                    .bg(Color::Rgb(0xe6, 0xe9, 0xef))
                    .underline()
                    .underline_color(Color::Yellow),
            ),
            Span::borrowed("dark", Style::fg(Color::Green).bg(Color::Rgb(0, 0, 0))),
        ]);
        let before = line.clone();
        Palette::dark().adapt_line_colors(&mut line);
        assert_eq!(line, before);
        light.adapt_lines_colors(std::slice::from_mut(&mut line));
        assert_eq!(line.0[0].style.fg, light.light_green);
        assert_eq!(line.0[1].style.fg, light.light_cyan);
        assert_eq!(line.0[1].style.underline_color, Some(light.light_yellow));
        assert_eq!(line.0[2].style.fg, Color::Green);
    }
}
