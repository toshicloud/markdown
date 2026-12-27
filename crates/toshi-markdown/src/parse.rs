use std::borrow::Cow;

use crate::types::{Color, Style};
use pulldown_cmark::HeadingLevel;

pub(super) fn leading_spaces_at(text: &str, byte_offset: usize) -> usize {
    let line_start = text[..byte_offset].rfind('\n').map_or(0, |pos| pos + 1);
    text[line_start..]
        .bytes()
        .take_while(|&b| b == b' ')
        .count()
}

pub(super) fn heading_level_num(level: HeadingLevel) -> usize {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

pub(super) fn strip_fence_indent(line: &str, indent: usize) -> Cow<'_, str> {
    if indent == 0 {
        return Cow::Borrowed(line);
    }
    let bytes = line.as_bytes();
    let mut col = 0usize;
    let mut pos = 0usize;
    while col < indent && pos < bytes.len() {
        match bytes[pos] {
            b' ' => {
                col += 1;
                pos += 1;
            }
            b'\t' => {
                let next_col = col + (4 - col % 4);
                if next_col >= indent {
                    let leftover = next_col - indent;
                    if leftover == 0 {
                        return Cow::Borrowed(&line[pos + 1..]);
                    }
                    let mut out = String::with_capacity(leftover + line.len() - (pos + 1));
                    for _ in 0..leftover {
                        out.push(' ');
                    }
                    out.push_str(&line[pos + 1..]);
                    return Cow::Owned(out);
                }
                col = next_col;
                pos += 1;
            }
            _ => break,
        }
    }
    Cow::Borrowed(&line[pos..])
}

/// A CommonMark line ending span from [`next_fence_line`].
#[derive(Clone, Copy, Debug)]
pub(super) struct FenceLine<'a> {
    /// Line content without its `\r\n`, `\n`, or bare `\r` terminator.
    pub(super) line: &'a str,
    /// Byte offset after the terminator, or `None` for a trailing `\r` at EOF that a next
    /// chunk may extend into `\r\n`.
    pub(super) next: Option<usize>,
}

/// Find the next `\r\n`, `\n`, or bare `\r` line ending at or after `pos` in `text`.
pub(super) fn next_fence_line(text: &str, pos: usize) -> Option<FenceLine<'_>> {
    let bytes = text.as_bytes();
    let end = pos
        + bytes
            .get(pos..)?
            .iter()
            .position(|&b| b == b'\n' || b == b'\r')?;
    let line = &text[pos..end];
    match bytes[end] {
        b'\r' if end + 1 == bytes.len() => Some(FenceLine { line, next: None }),
        b'\r' if bytes[end + 1] == b'\n' => Some(FenceLine {
            line,
            next: Some(end + 2),
        }),
        b'\r' => Some(FenceLine {
            line,
            next: Some(end + 1),
        }),
        _ => Some(FenceLine {
            line,
            next: Some(end + 1),
        }),
    }
}

pub(super) fn strip_blockquote_prefixes(line: &str, depth: usize) -> Option<&str> {
    let mut s = line;
    for _ in 0..depth {
        s = strip_up_to_3_spaces(s);
        let rest = s.strip_prefix('>')?;
        s = rest.strip_prefix(' ').unwrap_or(rest);
    }
    Some(s)
}

pub(super) fn fenced_block_closed(source: &str, blockquote_depth: usize) -> bool {
    let mut lines = source.lines();
    let Some(first) = lines.next() else {
        return true;
    };
    let first_inner = strip_blockquote_prefixes(first, blockquote_depth).unwrap_or(first);
    let Some((_, fence_ch, fence_len, _)) = parse_fence_open(first_inner) else {
        return true;
    };
    let Some(last) = lines.last() else {
        return false;
    };
    let Some(last_inner) = strip_blockquote_prefixes(last, blockquote_depth) else {
        return false;
    };
    is_fence_close(last_inner, fence_ch, fence_len)
}

pub(super) fn list_item_hang(line: &str) -> Option<usize> {
    if parse_unordered_list(line) {
        let indent = line.bytes().take_while(|&b| b == b' ').count();
        let level = indent / 2;
        return Some(level * 2 + 2);
    }
    if let Some((level, marker, _)) = parse_ordered_list(line) {
        return Some(level * 2 + marker.len() + 1);
    }
    None
}

// ---------------------------------------------------------------------------
// Block detectors
// ---------------------------------------------------------------------------

pub(super) fn strip_up_to_3_spaces(line: &str) -> &str {
    let mut s = line;
    for _ in 0..3 {
        if let Some(rest) = s.strip_prefix(' ') {
            s = rest;
        } else {
            break;
        }
    }
    s
}

pub(super) fn parse_fence_open(line: &str) -> Option<(usize, char, usize, &str)> {
    let s = strip_up_to_3_spaces(line);
    let indent = line.len() - s.len();
    let fence_ch = s.chars().next()?;
    if fence_ch != '`' && fence_ch != '~' {
        return None;
    }
    let fence_len = s.chars().take_while(|&c| c == fence_ch).count();
    if fence_len < 3 {
        return None;
    }
    let rest = &s[fence_len..];
    // Backtick fence info strings cannot contain backticks (CommonMark fenced code blocks).
    if fence_ch == '`' && rest.contains('`') {
        return None;
    }
    let lang = rest.split_whitespace().next().unwrap_or("");
    Some((indent, fence_ch, fence_len, lang))
}

/// Extract an optional display title from a fenced code block info string.
/// Recognizes `title="..."`, `filename="..."`, `file="..."` (quoted or bare) or a bare path/filename
/// after the language token (e.g. ```` ```rs src/main.rs ````).
pub(super) fn parse_fence_title(info: &str) -> Option<String> {
    let trimmed = info.trim();
    if trimmed.is_empty() {
        return None;
    }
    let first_end = trimmed.find(char::is_whitespace)?;
    let rest = trimmed[first_end..].trim();
    if rest.is_empty() {
        return None;
    }

    // First look for explicit key=value metadata.
    let mut pos = 0usize;
    let bytes = rest.as_bytes();
    while pos < bytes.len() {
        while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
            pos += 1;
        }
        if pos >= bytes.len() {
            break;
        }
        let key_start = pos;
        while pos < bytes.len() && bytes[pos] != b'=' && !bytes[pos].is_ascii_whitespace() {
            pos += 1;
        }
        if pos < bytes.len() && bytes[pos] == b'=' {
            let key = &rest[key_start..pos];
            pos += 1;
            let val = if let Some(q) = rest[pos..]
                .chars()
                .next()
                .filter(|&c| c == '"' || c == '\'')
            {
                let v_start = pos + 1;
                let end = rest[v_start..].find(q).map_or(rest.len(), |i| v_start + i);
                pos = (end + 1).min(rest.len());
                &rest[v_start..end]
            } else {
                let v_start = pos;
                while pos < bytes.len() && !bytes[pos].is_ascii_whitespace() {
                    pos += 1;
                }
                &rest[v_start..pos]
            };
            if (key.eq_ignore_ascii_case("title")
                || key.eq_ignore_ascii_case("filename")
                || key.eq_ignore_ascii_case("file"))
                && !val.trim().is_empty()
            {
                return Some(val.trim().to_owned());
            }
        }
    }

    // Fall back to a bare path/filename token after the language (ignoring `{...}` and `k=v`).
    let first_extra = rest.split_whitespace().next()?;
    if !first_extra.starts_with('{') && !first_extra.contains('=') {
        return Some(first_extra.to_owned());
    }
    None
}

pub(super) fn is_fence_close(line: &str, fence_ch: char, min_len: usize) -> bool {
    let s = strip_up_to_3_spaces(line);
    let count = s.chars().take_while(|&c| c == fence_ch).count();
    count >= min_len && s[count..].trim().is_empty()
}

pub(super) fn is_horizontal_rule(line: &str) -> bool {
    let s = strip_up_to_3_spaces(line).trim_end();
    let mut marker: Option<char> = None;
    let mut count = 0usize;
    for c in s.chars() {
        if c == ' ' || c == '\t' {
            continue;
        }
        if c == '-' || c == '*' || c == '_' {
            match marker {
                None => marker = Some(c),
                Some(m) if m == c => {}
                Some(_) => return false,
            }
            count += 1;
        } else {
            return false;
        }
    }
    count >= 3
}

pub(super) fn parse_heading(line: &str) -> Option<(usize, &str)> {
    let s = strip_up_to_3_spaces(line);
    let level = s.bytes().take_while(|&b| b == b'#').count();
    if !(1..=6).contains(&level) {
        return None;
    }
    let rest = &s[level..];
    if !rest.is_empty() && !rest.starts_with(' ') && !rest.starts_with('\t') {
        return None;
    }
    let trimmed = rest.trim();
    // Strip optional closing `#` sequence preceded by whitespace.
    let without_trailing = trimmed.trim_end_matches('#');
    let content = if without_trailing.len() < trimmed.len()
        && (without_trailing.is_empty() || without_trailing.ends_with(' '))
    {
        without_trailing.trim_end()
    } else {
        trimmed
    };
    Some((level, content))
}

pub(super) fn heading_style(level: usize) -> Style {
    match level {
        1 => Style::fg(Color::Cyan).bold(),
        2 => Style::fg(Color::Blue).bold(),
        _ => Style::default().bold(),
    }
}

pub(super) fn parse_blockquote(line: &str) -> Option<(usize, &str)> {
    let mut s = strip_up_to_3_spaces(line);
    let mut depth = 0usize;
    while let Some(rest) = s.strip_prefix('>') {
        depth += 1;
        s = rest.strip_prefix(' ').unwrap_or(rest);
        // Allow optional spaces before a nested `>`.
        let trimmed_start = s.trim_start_matches(' ');
        if trimmed_start.starts_with('>') {
            s = trimmed_start;
        } else {
            break;
        }
    }
    if depth == 0 { None } else { Some((depth, s)) }
}

pub(super) fn parse_unordered_list(line: &str) -> bool {
    let indent = line.bytes().take_while(|&b| b == b' ').count();
    let rest = &line[indent..];
    rest.starts_with("- ") || rest.starts_with("* ") || rest.starts_with("+ ")
}

pub(super) fn parse_ordered_list(line: &str) -> Option<(usize, &str, &str)> {
    let indent = line.bytes().take_while(|&b| b == b' ').count();
    let rest = &line[indent..];
    let digits = rest.bytes().take_while(|b| b.is_ascii_digit()).count();
    if digits == 0 || digits > 9 {
        return None;
    }
    let after_digits = &rest[digits..];
    let delim = after_digits.as_bytes().first().copied()?;
    if delim != b'.' && delim != b')' {
        return None;
    }
    let after_delim = &after_digits[1..];
    let content = after_delim.strip_prefix(' ')?;
    let marker = &rest[..=digits];
    Some((indent / 2, marker, content))
}
