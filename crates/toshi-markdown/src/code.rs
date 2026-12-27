//! Line-by-line syntax highlighting, and the frame code blocks are drawn in.

use std::borrow::Cow;

use super::inline::{push_char, push_span, spans_width};
use crate::types::{Color, Line, Span, Style, char_width, clip_spans};

#[path = "code_state.rs"]
mod code_state;
#[path = "code_tree.rs"]
mod code_tree;

pub use super::code_tables::Lang;
#[cfg(test)]
pub(super) use code_state::LONGEST_LINE;
pub use code_state::{HighlightState, highlight_code_line_stateful};

const TAB_WIDTH: usize = 4;

// ---------------------------------------------------------------------------
// Fenced Code Blocks & Syntax Highlighting
// ---------------------------------------------------------------------------

#[cfg(test)]
pub(super) fn render_code_header(lang: &str, blockquote_depth: usize, width: usize) -> Line {
    render_code_header_with_title(lang, None, blockquote_depth, width)
}

/// The line above a code block: its language and title, inside `blockquote_depth` quote bars, cut to
/// `width` columns.
#[must_use]
pub fn render_code_header_with_title(
    lang: &str,
    title: Option<&str>,
    blockquote_depth: usize,
    width: usize,
) -> Line {
    let grey = Style::fg(Color::Grey);
    let mut spans = Vec::new();
    if blockquote_depth > 0 {
        spans.push(Span::owned("▎ ".repeat(blockquote_depth), grey));
    }
    let clean_title = title.map(str::trim).filter(|t| !t.is_empty());
    match (lang.is_empty(), clean_title) {
        (true, None) => spans.push(Span::borrowed("┌───", grey)),
        (false, None) => {
            spans.push(Span::borrowed("┌─ ", grey));
            spans.push(Span::new(lang, Style::fg(Color::Cyan)));
        }
        (true, Some(t)) => {
            spans.push(Span::borrowed("┌─ ", grey));
            spans.push(Span::new(t, Style::default().bold()));
        }
        (false, Some(t)) => {
            spans.push(Span::borrowed("┌─ ", grey));
            spans.push(Span::new(lang, Style::fg(Color::Cyan)));
            spans.push(Span::borrowed(" · ", grey));
            spans.push(Span::new(t, Style::default().bold()));
        }
    }
    Line(clip_spans(spans, width))
}

/// Whether a fence of `lang` draws as a directory tree, whose columns depend on all of its lines.
pub(super) fn is_tree_fence(lang: &str) -> bool {
    code_tree::is_tree_fence(lang)
}

/// The line below a closed code block, inside `blockquote_depth` quote bars.
#[must_use]
pub fn render_code_footer(blockquote_depth: usize, width: usize) -> Line {
    let grey = Style::fg(Color::Grey);
    let mut spans = Vec::new();
    if blockquote_depth > 0 {
        spans.push(Span::owned("▎ ".repeat(blockquote_depth), grey));
    }
    spans.push(Span::borrowed("└───", grey));
    Line(clip_spans(spans, width))
}

const STATIC_BQ_PREFIX: &str = "▎ ▎ ▎ ▎ ▎ ▎ ▎ ▎ ";
const BQ_UNIT_LEN: usize = "▎ ".len();

struct CodePrefix {
    spans: [Span; 2],
    len: usize,
}

impl CodePrefix {
    fn new(blockquote_depth: usize) -> Self {
        let grey = Style::fg(Color::Grey);
        if blockquote_depth == 0 {
            Self {
                spans: [Span::borrowed("│ ", grey), Span::default()],
                len: 1,
            }
        } else {
            let bq = if blockquote_depth <= STATIC_BQ_PREFIX.len() / BQ_UNIT_LEN {
                Span::borrowed(&STATIC_BQ_PREFIX[..blockquote_depth * BQ_UNIT_LEN], grey)
            } else {
                Span::owned("▎ ".repeat(blockquote_depth), grey)
            };
            Self {
                spans: [bq, Span::borrowed("│ ", grey)],
                len: 2,
            }
        }
    }

    fn as_slice(&self) -> &[Span] {
        &self.spans[..self.len]
    }
}

#[inline]
fn is_printable_ascii_byte(b: u8) -> bool {
    b.wrapping_sub(0x20) < 0x5f
}

fn push_ascii_run(spans: &mut Vec<Span>, run: &str, style: Style) {
    if let Some(last) = spans.last_mut()
        && last.style == style
    {
        last.text.to_mut().push_str(run);
    } else {
        spans.push(Span {
            text: Cow::Owned(run.to_owned()),
            style,
        });
    }
}

#[inline]
pub(super) fn push_code_span(spans: &mut Vec<Span>, text: &str, style: Style) {
    if text.is_empty() {
        return;
    }
    if text.bytes().all(is_printable_ascii_byte) {
        push_ascii_run(spans, text, style);
    } else {
        push_span(spans, text, style);
    }
}

fn new_code_line(prefix: &[Span], extra_cap: usize) -> Vec<Span> {
    let mut line = Vec::with_capacity(prefix.len() + extra_cap);
    line.extend_from_slice(prefix);
    line
}

#[cfg(test)]
pub(super) fn render_code_block(
    lines: &[Cow<'_, str>],
    lang: &str,
    closed: bool,
    blockquote_depth: usize,
    width: usize,
    out: &mut Vec<Line>,
) {
    render_code_block_with_title(lines, lang, None, closed, blockquote_depth, width, out);
}

pub(super) fn render_code_block_with_title(
    lines: &[Cow<'_, str>],
    lang: &str,
    title: Option<&str>,
    closed: bool,
    blockquote_depth: usize,
    width: usize,
    out: &mut Vec<Line>,
) {
    out.push(render_code_header_with_title(
        lang,
        title,
        blockquote_depth,
        width,
    ));

    let prefix = CodePrefix::new(blockquote_depth);
    let prefix_slice = prefix.as_slice();
    let avail = width.saturating_sub(spans_width(prefix_slice)).max(1);
    out.reserve(lines.len() + usize::from(closed));

    if code_tree::is_tree_fence(lang) {
        for spans in code_tree::render_tree_lines(lines, avail) {
            wrap_code_spans_into(&spans, prefix_slice, avail, out);
        }
    } else {
        let detected = detect_lang(lang);
        let mut state = HighlightState::Normal;
        let mut highlighted = Vec::new();
        for code_line in lines {
            highlighted.clear();
            code_state::highlight_code_line_into(detected, code_line, &mut state, &mut highlighted);
            wrap_code_spans_into(&highlighted, prefix_slice, avail, out);
        }
    }

    // Footer line only when fence is closed (streaming-safe).
    if closed {
        out.push(render_code_footer(blockquote_depth, width));
    }
}

/// One highlighted code line behind its left border, wrapped to `width` columns with tabs expanded.
#[must_use]
pub fn wrap_code_spans(spans: &[Span], blockquote_depth: usize, width: usize) -> Vec<Line> {
    let prefix = CodePrefix::new(blockquote_depth);
    let prefix_slice = prefix.as_slice();
    let avail = width.saturating_sub(spans_width(prefix_slice)).max(1);
    let mut out = Vec::new();
    wrap_code_spans_into(spans, prefix_slice, avail, &mut out);
    out
}

fn wrap_code_spans_into(spans: &[Span], prefix: &[Span], avail: usize, out: &mut Vec<Line>) {
    let extra_cap = spans.len().min(16);
    let mut cur = new_code_line(prefix, extra_cap);
    let mut used = 0usize;

    for sp in spans {
        let bytes = sp.text.as_bytes();
        let len = bytes.len();
        let mut i = 0usize;
        while i < len {
            let b = bytes[i];
            if is_printable_ascii_byte(b) {
                let room = avail.saturating_sub(used);
                if used > 0 && room == 0 {
                    out.push(Line(std::mem::replace(
                        &mut cur,
                        new_code_line(prefix, extra_cap),
                    )));
                    used = 0;
                    continue;
                }
                let take_max = room.max(1).min(len - i);
                let end_limit = i + take_max;
                let mut j = i + 1;
                while j < end_limit && is_printable_ascii_byte(bytes[j]) {
                    j += 1;
                }
                push_ascii_run(&mut cur, &sp.text[i..j], sp.style);
                used += j - i;
                i = j;
                continue;
            }
            if b == b'\t' {
                // Expand tab to the next 4-column tab stop.
                let pad = TAB_WIDTH - (used % TAB_WIDTH);
                for _ in 0..pad {
                    if used > 0 && used + 1 > avail {
                        out.push(Line(std::mem::replace(
                            &mut cur,
                            new_code_line(prefix, extra_cap),
                        )));
                        used = 0;
                    }
                    push_char(&mut cur, ' ', sp.style);
                    used += 1;
                }
                i += 1;
                continue;
            }
            let Some(c) = sp.text[i..].chars().next() else {
                break;
            };
            let w = char_width(c);
            if used > 0 && used + w > avail {
                out.push(Line(std::mem::replace(
                    &mut cur,
                    new_code_line(prefix, extra_cap),
                )));
                used = 0;
            }
            push_char(&mut cur, c, sp.style);
            used += w;
            i += c.len_utf8();
        }
    }
    out.push(Line(cur));
}

/// The language a fence token names (case-insensitive), or [`Lang::Plain`] for an unknown one.
#[must_use]
pub fn detect_lang(lang: &str) -> Lang {
    match lang.to_ascii_lowercase().as_str() {
        "rs" | "rust" => Lang::Rust,
        "ts" | "js" | "tsx" | "jsx" | "mjs" | "cjs" | "typescript" | "javascript" => Lang::JsTs,
        "py" | "python" => Lang::Python,
        "sh" | "zsh" | "bash" | "shell" => Lang::Shell,
        "json" | "jsonc" => Lang::Json,
        "toml" => Lang::Toml,
        "yml" | "yaml" => Lang::Yaml,
        "go" | "golang" => Lang::Go,
        "sql" => Lang::Sql,
        "diff" | "patch" | "udiff" => Lang::Diff,
        "c" | "h" => Lang::C,
        "cpp" | "cxx" | "c++" | "hpp" | "hh" | "hxx" | "h++" => Lang::Cpp,
        "java" => Lang::Java,
        "cs" | "csharp" => Lang::CSharp,
        "kt" | "kts" | "kotlin" => Lang::Kotlin,
        "swift" => Lang::Swift,
        "rb" | "ruby" => Lang::Ruby,
        "php" => Lang::Php,
        "html" | "htm" => Lang::Html,
        "xml" | "svg" => Lang::Xml,
        "css" | "scss" | "sass" | "less" => Lang::Css,
        "dockerfile" | "docker" => Lang::Dockerfile,
        "ini" | "env" | "dotenv" | "cfg" | "conf" | "properties" => Lang::Ini,
        "console" | "shell-session" | "sh-session" | "terminal" => Lang::Console,
        _ => Lang::Plain,
    }
}

/// Token accepted by [`highlight_code_line`] for a file path (`"rs"` -> `"rust"`, `"tsx"` -> `"ts"`),
/// or `""` when the extension has no highlighter.
#[must_use]
pub fn lang_name_for_path(path: &str) -> &'static str {
    let file = path.rsplit(['/', '\\']).next().unwrap_or(path);
    if file.eq_ignore_ascii_case("dockerfile") {
        return "dockerfile";
    }
    let Some((_, ext)) = file.rsplit_once('.') else {
        return "";
    };
    match ext.to_ascii_lowercase().as_str() {
        "rs" => "rust",
        "ts" | "js" | "tsx" | "jsx" | "mjs" | "cjs" => "ts",
        "py" => "python",
        "sh" | "zsh" | "bash" => "shell",
        "json" => "json",
        "toml" => "toml",
        "yml" | "yaml" => "yaml",
        "go" => "go",
        "sql" => "sql",
        "diff" | "patch" => "diff",
        "c" | "h" => "c",
        "cpp" | "cxx" | "hpp" | "hh" | "hxx" => "cpp",
        "java" => "java",
        "cs" => "cs",
        "kt" | "kts" => "kotlin",
        "swift" => "swift",
        "rb" => "ruby",
        "php" => "php",
        "html" | "htm" => "html",
        "xml" | "svg" => "xml",
        "css" | "scss" | "sass" | "less" => "css",
        "ini" | "env" | "cfg" | "conf" | "properties" => "ini",
        _ => "",
    }
}

/// Highlight one `line` on its own, in the language the token `norm_lang` names ([`detect_lang`]).
#[must_use]
pub fn highlight_code_line(line: &str, norm_lang: &str) -> Vec<Span> {
    let mut state = HighlightState::Normal;
    highlight_code_line_stateful(detect_lang(norm_lang), line, &mut state)
}

pub(super) fn rust_char_literal_end(line: &str, start: usize) -> Option<usize> {
    let rest = &line[start + 1..];
    let mut chars = rest.chars();
    let first = chars.next()?;
    if first == '\'' {
        return None;
    }
    let mut pos = start + 1 + first.len_utf8();
    if first == '\\' {
        let esc = chars.next()?;
        pos += esc.len_utf8();
        if esc == 'u' && line[pos..].starts_with('{') {
            let close_brace = line[pos..].find('}')?;
            pos += close_brace + 1;
        } else if esc == 'x' {
            for _ in 0..2 {
                let c = line[pos..].chars().next()?;
                pos += c.len_utf8();
            }
        }
    }
    if line[pos..].starts_with('\'') {
        Some(pos + 1)
    } else {
        None
    }
}

#[cfg(test)]
#[path = "rich_render_tests.rs"]
mod rich_render_tests;

#[cfg(test)]
mod tests {
    use super::*;

    fn reference_wrap(spans: &[Span], blockquote_depth: usize, width: usize) -> Vec<Line> {
        let grey = Style::fg(Color::Grey);
        let prefix: Vec<Span> = if blockquote_depth > 0 {
            vec![
                Span::owned("▎ ".repeat(blockquote_depth), grey),
                Span::borrowed("│ ", grey),
            ]
        } else {
            vec![Span::borrowed("│ ", grey)]
        };
        let avail = width.saturating_sub(spans_width(&prefix)).max(1);
        let mut out = Vec::new();
        let mut cur = prefix.clone();
        let mut used = 0usize;
        for sp in spans {
            for c in sp.text.chars() {
                if c == '\t' {
                    let pad = TAB_WIDTH - (used % TAB_WIDTH);
                    for _ in 0..pad {
                        if used > 0 && used + 1 > avail {
                            out.push(Line(std::mem::replace(&mut cur, prefix.clone())));
                            used = 0;
                        }
                        push_char(&mut cur, ' ', sp.style);
                        used += 1;
                    }
                    continue;
                }
                let w = char_width(c);
                if used > 0 && used + w > avail {
                    out.push(Line(std::mem::replace(&mut cur, prefix.clone())));
                    used = 0;
                }
                push_char(&mut cur, c, sp.style);
                used += w;
            }
        }
        out.push(Line(cur));
        out
    }

    #[test]
    fn detect_lang_and_path_are_ascii_case_insensitive() {
        for (raw, expected) in [
            ("rs", Lang::Rust),
            ("Rust", Lang::Rust),
            ("RS", Lang::Rust),
            ("ts", Lang::JsTs),
            ("TSX", Lang::JsTs),
            ("JavaScript", Lang::JsTs),
            ("Py", Lang::Python),
            ("PYTHON", Lang::Python),
            ("Sh", Lang::Shell),
            ("BASH", Lang::Shell),
            ("zsh", Lang::Shell),
            ("SHELL", Lang::Shell),
            ("Json", Lang::Json),
            ("TOML", Lang::Toml),
            ("yml", Lang::Yaml),
            ("YaMl", Lang::Yaml),
            ("GO", Lang::Go),
            ("Sql", Lang::Sql),
            ("unknown", Lang::Plain),
            ("", Lang::Plain),
        ] {
            assert!(detect_lang(raw) == expected, "detect_lang({raw:?})");
        }
        for (path, expected) in [
            ("src/main.RS", "rust"),
            ("a\\b\\App.TSX", "ts"),
            ("lib/mod.MJS", "ts"),
            ("cfg/app.YML", "yaml"),
            ("Makefile", ""),
            ("notes.txt", ""),
        ] {
            assert_eq!(
                lang_name_for_path(path),
                expected,
                "lang_name_for_path({path:?})"
            );
        }
    }

    #[test]
    fn render_code_block_matches_reference_wrapping_and_sanitization() {
        let lines = vec![
            Cow::Borrowed("pub fn greet(name: &str) -> String { // comment"),
            Cow::Borrowed("\tlet msg = format!(\"hi {name} 漢字 👨‍👩‍👧\");"),
            Cow::Borrowed("\t\tlet count = 42usize + 1;"),
            Cow::Borrowed(""),
            Cow::Borrowed("}"),
        ];
        for bq in [0, 1, 3, 10] {
            for width in [5, 16, 40, 80] {
                for closed in [false, true] {
                    let mut got = Vec::new();
                    render_code_block(&lines, "Rust", closed, bq, width, &mut got);

                    let mut expected = vec![render_code_header("Rust", bq, width)];
                    for line in &lines {
                        let hl = highlight_code_line(line, "rust");
                        expected.extend(reference_wrap(&hl, bq, width));
                    }
                    if closed {
                        expected.push(render_code_footer(bq, width));
                    }
                    assert_eq!(got, expected, "bq={bq} width={width} closed={closed}");
                }
            }
        }

        // Unsafe char mutated directly into Span.text is still dropped identically.
        let mut dirty = Span::borrowed("", Style::fg(Color::Green));
        dirty.text = Cow::Owned("ab\x07cd\tef漢字".to_owned());
        let got = wrap_code_spans(&[dirty.clone()], 1, 8);
        let expected = reference_wrap(&[dirty], 1, 8);
        assert_eq!(got, expected);
    }
}
