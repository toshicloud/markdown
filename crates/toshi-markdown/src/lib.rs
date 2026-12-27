//! Streaming CommonMark/GFM Markdown renderer for terminals.
//!
//! Markdown goes in, styled [`Line`]s wrapped to a column width come out. The crate draws nothing
//! itself and depends on no terminal library: map [`Style`] and [`Color`] onto the one you use.
//!
//! - [`render`] and [`render_with_palette`] draw a whole document.
//! - [`StreamingMarkdownCache`] draws a growing one, redoing only what the new text can change. Its
//!   output is identical to a full render at every step.
//! - [`heal_streaming_tail`] completes the constructs a half-written reply ends inside, so raw markers
//!   do not flash on screen.
//! - [`code`] highlights single lines of source code.
//! - [`extract_code_blocks`] lists a document's fenced code blocks, to copy or save.
//!
//! Incomplete input, narrow widths and multibyte text never panic, and terminal escape sequences,
//! control characters and bidirectional overrides in the input never reach the rendered lines.
//!
//! # Examples
//!
//! ```
//! use toshi_markdown::{Palette, render, render_with_palette};
//!
//! let lines = render("# Title\n\nSome **bold** text.", 80);
//! assert_eq!(lines[0].text(), "Title");
//! assert!(lines[0].0[0].style.bold);
//! assert_eq!(lines[2].text(), "Some bold text.");
//!
//! let themed = render_with_palette("# Title", 80, &Palette::light());
//! assert_eq!(themed[0].0[0].style.fg, Palette::light().heading_fg);
//! ```
//!
//! Streaming a reply as it arrives:
//!
//! ```
//! use toshi_markdown::{Palette, StreamingMarkdownCache, render_with_palette};
//!
//! let palette = Palette::dark();
//! let mut cache = StreamingMarkdownCache::new();
//! cache.set_palette(&palette);
//!
//! let mut text = String::new();
//! for chunk in ["Some **bo", "ld** text\n\n- it", "em\n"] {
//!     text.push_str(chunk);
//!     let lines = cache.render_append_streaming(&text, 80, true);
//!     assert!(!lines[0].text().contains('*'));
//! }
//!
//! // Once the reply has ended, the lines are those of a full render.
//! let settled = cache.render_append_streaming(&text, 80, false);
//! assert_eq!(settled, render_with_palette(&text, 80, &palette));
//! ```

#![warn(missing_docs)]
#![forbid(unsafe_code)]

mod badges;
mod block;
pub mod code;
mod code_blocks;
#[cfg(test)]
mod code_blocks_tests;
mod code_tables;
mod file_icons;
mod heal;
#[cfg(test)]
mod heal_tests;
mod inline;
mod parse;
#[cfg(test)]
mod perf_parity_tests;
mod ref_def;
#[cfg(test)]
mod ref_def_tests;
#[cfg(test)]
mod stream_regressions;
mod streaming;
mod table;
#[cfg(test)]
mod test_palettes;
#[cfg(test)]
mod tests;
mod types;

use pulldown_cmark::Options;

pub use code_blocks::{CodeBlock, extract_code_blocks};
pub use heal::{HealMemory, heal_streaming_tail};
pub use streaming::StreamingMarkdownCache;
pub use types::{
    Color, Line, Palette, PaletteKind, Span, Style, char_width, clip_line, clip_spans,
    contrast_ratio, relative_luminance, sanitize_terminal_text, str_width, truncate,
};

/// Render Markdown `text` into styled [`Line`]s wrapped to `width` columns, in generic ANSI colors.
#[must_use]
pub fn render(text: &str, width: usize) -> Vec<Line> {
    render_with_inline_code(text, width, block::InlineCodeStyle::default())
}

/// [`render`] in the colors of `palette`, with branch, pull-request and file-type decorations.
///
/// On a light palette the generic ANSI colors of code and callouts are replaced by readable ones.
#[must_use]
pub fn render_with_palette(text: &str, width: usize, palette: &Palette) -> Vec<Line> {
    let mut out =
        render_with_inline_code(text, width, block::InlineCodeStyle::from_palette(palette));
    palette.adapt_lines_colors(&mut out);
    out
}

fn render_with_inline_code(
    text: &str,
    width: usize,
    inline_code: block::InlineCodeStyle,
) -> Vec<Line> {
    if text.is_empty() {
        return Vec::new();
    }
    let width = width.max(1);
    let mut out: Vec<Line> = Vec::new();
    block::render_raw_with_context(text, width, None, inline_code, &mut out);
    // Trim trailing blank line if any.
    while block::is_blank_line(out.last()) {
        out.pop();
    }
    out
}

/// Explicit GFM parser options (never `Options::all()`).
fn markdown_options() -> Options {
    Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TABLES | Options::ENABLE_TASKLISTS
}
