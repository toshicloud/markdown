//! Stateful line-by-line tokenizer for fenced code blocks.

use super::super::code_tables::{Lang, is_keyword, is_type_name};
use super::super::inline::push_char;
use super::{push_code_span, rust_char_literal_end};
use crate::types::{Color, Span, Style};

/// Lines longer than this byte limit render plain while keeping lexer state intact.
pub(crate) const LONGEST_LINE: usize = 4096;

/// Persistent cross-line lexical state carried between consecutive code lines.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HighlightState {
    /// Normal code context.
    #[default]
    Normal,
    /// Inside a `/* ... */` block comment with nesting depth (Rust nests; others stay 1).
    BlockComment(u8),
    /// Inside a Rust raw string (`r"..."`, `r#"..."#`, `br#"..."#`) with `#` count.
    RawString(u8),
    /// Inside a Python/Kotlin triple-quoted string (`b'"'` or `b'\''`).
    TripleQuote(u8),
    /// Inside a JS/TS template literal or Go raw backtick string.
    TemplateLiteral,
    /// Inside an HTML/XML `<!-- ... -->` comment.
    HtmlComment,
}

#[derive(Clone, Copy)]
struct Palette {
    kw: Style,
    str_: Style,
    cmt: Style,
    num: Style,
    sym: Style,
    plain: Style,
}

impl Palette {
    fn default_tokens() -> Self {
        Self {
            kw: Style::fg(Color::Magenta),
            str_: Style::fg(Color::Green),
            cmt: Style::fg(Color::Grey).italic(),
            num: Style::fg(Color::Yellow),
            sym: Style::fg(Color::Cyan),
            plain: Style::default(),
        }
    }
}

/// Highlight one `line` of `lang`, updating `state` to the end-of-line lexical state.
///
/// Pass the same `state` for consecutive lines, so a comment or string spanning them keeps its color.
pub fn highlight_code_line_stateful(
    lang: Lang,
    line: &str,
    state: &mut HighlightState,
) -> Vec<Span> {
    let mut out = Vec::new();
    highlight_code_line_into(lang, line, state, &mut out);
    out
}

pub(super) fn highlight_code_line_into(
    lang: Lang,
    line: &str,
    state: &mut HighlightState,
    out: &mut Vec<Span>,
) {
    if lang == Lang::Plain || line.is_empty() || line.len() > LONGEST_LINE {
        out.push(Span::new(line, Style::default()));
        return;
    }

    match lang {
        Lang::Diff => {
            highlight_diff_line(line, out);
            return;
        }
        Lang::Console => {
            highlight_console_line(line, out);
            return;
        }
        Lang::Html | Lang::Xml => {
            highlight_markup_line(line, state, out);
            return;
        }
        _ => {}
    }

    let pal = Palette::default_tokens();
    out.reserve(line.len() / 6 + 4);
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;

    // Resume any cross-line construct before entering normal tokenization.
    match *state {
        HighlightState::Normal => {}
        HighlightState::BlockComment(depth) => {
            let (end, next_state) = scan_block_comment(bytes, 0, depth, lang == Lang::Rust);
            push_code_span(out, &line[..end], pal.cmt);
            *state = next_state;
            if end >= len {
                return;
            }
            i = end;
        }
        HighlightState::RawString(hashes) => {
            let (end, next_state) = scan_raw_string(bytes, 0, hashes);
            push_code_span(out, &line[..end], pal.str_);
            *state = next_state;
            if end >= len {
                return;
            }
            i = end;
        }
        HighlightState::TripleQuote(quote) => {
            let (end, next_state) = scan_triple_quote(line, 0, quote, lang == Lang::Python);
            push_code_span(out, &line[..end], pal.str_);
            *state = next_state;
            if end >= len {
                return;
            }
            i = end;
        }
        HighlightState::TemplateLiteral => {
            let (end, next_state) = scan_template_literal(line, 0, lang == Lang::JsTs);
            push_code_span(out, &line[..end], pal.str_);
            *state = next_state;
            if end >= len {
                return;
            }
            i = end;
        }
        HighlightState::HtmlComment => {
            let (end, next_state) = scan_html_comment(bytes, 0);
            push_code_span(out, &line[..end], pal.cmt);
            *state = next_state;
            if end >= len {
                return;
            }
            i = end;
        }
    }

    // Line-scoped header fast paths when starting in normal state.
    if i == 0 && matches!(lang, Lang::Toml | Lang::Ini) {
        let trimmed = line.trim_start();
        if trimmed.starts_with('[') && !trimmed.starts_with("[ ") {
            let lead = line.len() - trimmed.len();
            if lead > 0 {
                push_code_span(out, &line[..lead], pal.plain);
            }
            let cmt_pos = trimmed
                .find('#')
                .or_else(|| (lang == Lang::Ini).then(|| trimmed.find(';')).flatten());
            if let Some(pos) = cmt_pos {
                push_code_span(out, &trimmed[..pos], pal.sym);
                push_code_span(out, &trimmed[pos..], pal.cmt);
            } else {
                push_code_span(out, trimmed, pal.sym);
            }
            return;
        }
    }
    if i == 0 && matches!(lang, Lang::C | Lang::Cpp) {
        let trimmed = line.trim_start();
        if trimmed.starts_with('#') {
            let lead = line.len() - trimmed.len();
            if lead > 0 {
                push_code_span(out, &line[..lead], pal.plain);
            }
            if let Some(pos) = trimmed.find("//") {
                push_code_span(out, &trimmed[..pos], pal.sym);
                push_code_span(out, &trimmed[pos..], pal.cmt);
            } else {
                push_code_span(out, trimmed, pal.sym);
            }
            return;
        }
    }

    while i < len {
        let b = bytes[i];

        if !b.is_ascii() {
            if let Some(ch) = line[i..].chars().next() {
                push_char(out, ch, pal.plain);
                i += ch.len_utf8();
            } else {
                break;
            }
            continue;
        }

        // Block comment open `/*`.
        if supports_block_comments(lang) && b == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            let (end, next_state) = scan_block_comment(bytes, i + 2, 1, lang == Lang::Rust);
            push_code_span(out, &line[i..end], pal.cmt);
            *state = next_state;
            i = end;
            continue;
        }

        // Line comments.
        if supports_slash_comments(lang) && b == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            push_code_span(out, &line[i..], pal.cmt);
            break;
        }
        if supports_hash_comments(lang) && b == b'#' {
            push_code_span(out, &line[i..], pal.cmt);
            break;
        }
        if lang == Lang::Ini && b == b';' {
            push_code_span(out, &line[i..], pal.cmt);
            break;
        }
        if lang == Lang::Sql && b == b'-' && i + 1 < len && bytes[i + 1] == b'-' {
            push_code_span(out, &line[i..], pal.cmt);
            break;
        }

        // Rust raw strings: r"...", r#"..."#, br#"..."#, cr#"..."#.
        if lang == Lang::Rust
            && let Some((content_start, hashes)) = match_rust_raw_string_open(bytes, i)
        {
            let (end, next_state) = scan_raw_string(bytes, content_start, hashes);
            push_code_span(out, &line[i..end], pal.str_);
            *state = next_state;
            i = end;
            continue;
        }

        // Python / Kotlin triple-quoted strings.
        if ((lang == Lang::Python && (b == b'"' || b == b'\''))
            || (lang == Lang::Kotlin && b == b'"'))
            && i + 2 < len
            && bytes[i + 1] == b
            && bytes[i + 2] == b
        {
            let (end, next_state) = scan_triple_quote(line, i + 3, b, lang == Lang::Python);
            push_code_span(out, &line[i..end], pal.str_);
            *state = next_state;
            i = end;
            continue;
        }

        // Double-quoted strings (and JSON keys).
        if b == b'"' {
            let start = i;
            i = scan_quoted_string(line, i + 1, b'"', lang != Lang::Sql);
            let style = if lang == Lang::Json && line[i..].trim_start().starts_with(':') {
                pal.sym
            } else {
                pal.str_
            };
            push_code_span(out, &line[start..i], style);
            continue;
        }

        // Single-quoted strings / Rust lifetimes & char literals.
        if b == b'\'' {
            if lang == Lang::Rust {
                if let Some(end) = rust_char_literal_end(line, i) {
                    push_code_span(out, &line[i..end], pal.str_);
                    i = end;
                    continue;
                }
                let start = i;
                i += 1;
                while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                    i += 1;
                }
                let style = if i > start + 1 { pal.sym } else { pal.plain };
                push_code_span(out, &line[start..i], style);
                continue;
            }
            if matches!(
                lang,
                Lang::C | Lang::Cpp | Lang::Java | Lang::CSharp | Lang::Kotlin | Lang::Swift
            ) && let Some(end) = rust_char_literal_end(line, i)
            {
                push_code_span(out, &line[i..end], pal.str_);
                i = end;
                continue;
            }
            if supports_single_quoted_strings(lang) {
                let start = i;
                i = scan_quoted_string(line, i + 1, b'\'', lang != Lang::Sql);
                push_code_span(out, &line[start..i], pal.str_);
                continue;
            }
        }

        // Backtick template/raw strings in JS/TS and Go.
        if b == b'`' && matches!(lang, Lang::JsTs | Lang::Go) {
            let (end, next_state) = scan_template_literal(line, i + 1, lang == Lang::JsTs);
            push_code_span(out, &line[i..end], pal.str_);
            *state = next_state;
            i = end;
            continue;
        }

        // Numbers.
        if b.is_ascii_digit() {
            let start = i;
            i += 1;
            while i < len
                && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'.' || bytes[i] == b'_')
            {
                i += 1;
            }
            push_code_span(out, &line[start..i], pal.num);
            continue;
        }

        // Identifiers, keywords, macros, types, keys.
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            i += 1;
            while i < len
                && (bytes[i].is_ascii_alphanumeric()
                    || bytes[i] == b'_'
                    || (matches!(lang, Lang::Toml | Lang::Yaml | Lang::Css | Lang::Ini)
                        && bytes[i] == b'-'))
            {
                i += 1;
            }
            let word = &line[start..i];

            if lang == Lang::Rust && i < len && bytes[i] == b'!' {
                i += 1;
                push_code_span(out, &line[start..i], pal.sym);
                continue;
            }
            if matches!(lang, Lang::Toml | Lang::Ini) && line[i..].trim_start().starts_with('=') {
                push_code_span(out, word, pal.sym);
                continue;
            }
            if matches!(lang, Lang::Yaml | Lang::Css) && line[i..].trim_start().starts_with(':') {
                push_code_span(out, word, pal.sym);
                continue;
            }

            let style = if is_keyword(lang, word) {
                pal.kw
            } else if is_type_name(lang, word) {
                pal.sym
            } else {
                pal.plain
            };
            push_code_span(out, word, style);
            continue;
        }

        push_char(out, b as char, pal.plain);
        i += 1;
    }
}

fn supports_slash_comments(lang: Lang) -> bool {
    matches!(
        lang,
        Lang::Rust
            | Lang::JsTs
            | Lang::Go
            | Lang::C
            | Lang::Cpp
            | Lang::Java
            | Lang::CSharp
            | Lang::Kotlin
            | Lang::Swift
            | Lang::Php
    )
}

fn supports_block_comments(lang: Lang) -> bool {
    matches!(
        lang,
        Lang::Rust
            | Lang::JsTs
            | Lang::Go
            | Lang::C
            | Lang::Cpp
            | Lang::Java
            | Lang::CSharp
            | Lang::Kotlin
            | Lang::Swift
            | Lang::Php
            | Lang::Css
            | Lang::Sql
    )
}

fn supports_hash_comments(lang: Lang) -> bool {
    matches!(
        lang,
        Lang::Python
            | Lang::Shell
            | Lang::Toml
            | Lang::Yaml
            | Lang::Ruby
            | Lang::Php
            | Lang::Dockerfile
            | Lang::Ini
    )
}

fn supports_single_quoted_strings(lang: Lang) -> bool {
    matches!(
        lang,
        Lang::JsTs
            | Lang::Python
            | Lang::Shell
            | Lang::Sql
            | Lang::Toml
            | Lang::Yaml
            | Lang::Ruby
            | Lang::Php
            | Lang::Css
            | Lang::Ini
    )
}

fn scan_block_comment(
    bytes: &[u8],
    mut i: usize,
    mut depth: u8,
    nested: bool,
) -> (usize, HighlightState) {
    let len = bytes.len();
    while i + 1 < len {
        if nested && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            depth = depth.saturating_add(1);
            i += 2;
            continue;
        }
        if bytes[i] == b'*' && bytes[i + 1] == b'/' {
            depth = depth.saturating_sub(1);
            i += 2;
            if depth == 0 {
                return (i, HighlightState::Normal);
            }
            continue;
        }
        i += 1;
    }
    (len, HighlightState::BlockComment(depth.max(1)))
}

fn match_rust_raw_string_open(bytes: &[u8], i: usize) -> Option<(usize, u8)> {
    let len = bytes.len();
    let mut pos = i;
    if bytes[pos] == b'b' || bytes[pos] == b'c' {
        pos += 1;
    }
    if pos >= len || bytes[pos] != b'r' {
        return None;
    }
    pos += 1;
    let mut hashes = 0u8;
    while pos < len && bytes[pos] == b'#' {
        hashes = hashes.checked_add(1)?;
        pos += 1;
    }
    if pos < len && bytes[pos] == b'"' {
        Some((pos + 1, hashes))
    } else {
        None
    }
}

fn scan_raw_string(bytes: &[u8], mut i: usize, hashes: u8) -> (usize, HighlightState) {
    let len = bytes.len();
    let need = usize::from(hashes);
    while i < len {
        if bytes[i] == b'"' && i + 1 + need <= len {
            let mut matched = 0usize;
            while matched < need && bytes[i + 1 + matched] == b'#' {
                matched += 1;
            }
            if matched == need {
                return (i + 1 + need, HighlightState::Normal);
            }
        }
        i += 1;
    }
    (len, HighlightState::RawString(hashes))
}

fn scan_triple_quote(
    line: &str,
    mut i: usize,
    quote: u8,
    allow_escape: bool,
) -> (usize, HighlightState) {
    let bytes = line.as_bytes();
    let len = bytes.len();
    while i < len {
        if allow_escape && bytes[i] == b'\\' && i + 1 < len {
            i += 1;
            if let Some(ch) = line[i..].chars().next() {
                i += ch.len_utf8();
            }
            continue;
        }
        if bytes[i] == quote && i + 2 < len && bytes[i + 1] == quote && bytes[i + 2] == quote {
            return (i + 3, HighlightState::Normal);
        }
        if let Some(ch) = line[i..].chars().next() {
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    (len, HighlightState::TripleQuote(quote))
}

fn scan_template_literal(line: &str, mut i: usize, allow_escape: bool) -> (usize, HighlightState) {
    let bytes = line.as_bytes();
    let len = bytes.len();
    while i < len {
        if allow_escape && bytes[i] == b'\\' && i + 1 < len {
            i += 1;
            if let Some(ch) = line[i..].chars().next() {
                i += ch.len_utf8();
            }
            continue;
        }
        if bytes[i] == b'`' {
            return (i + 1, HighlightState::Normal);
        }
        if let Some(ch) = line[i..].chars().next() {
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    (len, HighlightState::TemplateLiteral)
}

fn scan_html_comment(bytes: &[u8], mut i: usize) -> (usize, HighlightState) {
    let len = bytes.len();
    while i + 2 < len {
        if bytes[i] == b'-' && bytes[i + 1] == b'-' && bytes[i + 2] == b'>' {
            return (i + 3, HighlightState::Normal);
        }
        i += 1;
    }
    (len, HighlightState::HtmlComment)
}

fn scan_quoted_string(line: &str, mut i: usize, quote: u8, allow_escape: bool) -> usize {
    let bytes = line.as_bytes();
    let len = bytes.len();
    while i < len {
        if allow_escape && bytes[i] == b'\\' && i + 1 < len {
            i += 1;
            if let Some(ch) = line[i..].chars().next() {
                i += ch.len_utf8();
            }
            continue;
        }
        if bytes[i] == quote {
            return i + 1;
        }
        if let Some(ch) = line[i..].chars().next() {
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    i
}

fn highlight_diff_line(line: &str, out: &mut Vec<Span>) {
    let style = if line.starts_with("diff ")
        || line.starts_with("index ")
        || line.starts_with("--- ")
        || line.starts_with("+++ ")
        || line == "---"
        || line == "+++"
        || line.starts_with("new file")
        || line.starts_with("deleted file")
        || line.starts_with("old mode")
        || line.starts_with("new mode")
        || line.starts_with("similarity ")
        || line.starts_with("rename ")
    {
        Style::fg(Color::Grey).dim()
    } else if line.starts_with("@@") {
        Style::fg(Color::Cyan).dim()
    } else if line.starts_with('+') {
        Style::fg(Color::Green)
    } else if line.starts_with('-') {
        Style::fg(Color::Red)
    } else {
        Style::default()
    };
    push_code_span(out, line, style);
}

fn highlight_console_line(line: &str, out: &mut Vec<Span>) {
    let trimmed = line.trim_start();
    let lead = line.len() - trimmed.len();
    let prompt_len =
        if trimmed.starts_with("$ ") || trimmed.starts_with("# ") || trimmed.starts_with("% ") {
            2
        } else {
            0
        };
    if prompt_len == 0 {
        push_code_span(out, line, Style::default());
        return;
    }
    if lead > 0 {
        push_code_span(out, &line[..lead], Style::default());
    }
    push_code_span(out, &trimmed[..prompt_len], Style::fg(Color::Cyan).dim());
    let mut shell_state = HighlightState::Normal;
    highlight_code_line_into(Lang::Shell, &trimmed[prompt_len..], &mut shell_state, out);
}

fn highlight_markup_line(line: &str, state: &mut HighlightState, out: &mut Vec<Span>) {
    let pal = Palette::default_tokens();
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;

    if *state == HighlightState::HtmlComment {
        let (end, next_state) = scan_html_comment(bytes, 0);
        push_code_span(out, &line[..end], pal.cmt);
        *state = next_state;
        if end >= len {
            return;
        }
        i = end;
    }

    while i < len {
        if bytes[i..].starts_with(b"<!--") {
            let (end, next_state) = scan_html_comment(bytes, i + 4);
            push_code_span(out, &line[i..end], pal.cmt);
            *state = next_state;
            i = end;
            continue;
        }
        if bytes[i] == b'<' {
            let close = line[i..].find('>').map_or(len, |p| i + p + 1);
            highlight_markup_tag(&line[i..close], pal, out);
            i = close;
            continue;
        }
        let next = line[i..].find('<').map_or(len, |p| i + p);
        push_code_span(out, &line[i..next], pal.plain);
        i = next;
    }
}

fn highlight_markup_tag(tag: &str, pal: Palette, out: &mut Vec<Span>) {
    let bytes = tag.as_bytes();
    let len = bytes.len();
    let open_end = if bytes.starts_with(b"</") { 2 } else { 1 };
    push_code_span(out, &tag[..open_end.min(len)], Style::fg(Color::Grey));
    let mut i = open_end.min(len);

    // Tag name.
    let name_start = i;
    while i < len && (bytes[i].is_ascii_alphanumeric() || matches!(bytes[i], b'-' | b'_' | b':')) {
        i += 1;
    }
    if i > name_start {
        push_code_span(out, &tag[name_start..i], pal.kw);
    }

    // Attributes and closing bracket.
    while i < len {
        let b = bytes[i];
        if b == b'"' || b == b'\'' {
            let start = i;
            i = scan_quoted_string(tag, i + 1, b, false);
            push_code_span(out, &tag[start..i], pal.str_);
            continue;
        }
        if b == b'>' || bytes[i..].starts_with(b"/>") {
            let end = if b == b'/' { (i + 2).min(len) } else { i + 1 };
            push_code_span(out, &tag[i..end], Style::fg(Color::Grey));
            i = end;
            continue;
        }
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            i += 1;
            while i < len
                && (bytes[i].is_ascii_alphanumeric() || matches!(bytes[i], b'-' | b'_' | b':'))
            {
                i += 1;
            }
            push_code_span(out, &tag[start..i], pal.num);
            continue;
        }
        if let Some(ch) = tag[i..].chars().next() {
            push_char(out, ch, pal.plain);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
}
