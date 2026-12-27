pub(super) use crate::types::truncate as truncate_str;
use crate::types::{Color, Line, Span, Style, char_width, str_width};

/// Distinguish concrete references from slash commands, ratios and code in backticks.
pub(super) fn is_path_or_url(text: &str) -> bool {
    let Some((first, rest)) = text.split_once('/') else {
        return false;
    };
    if text.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    if let Some((scheme, target)) = text.split_once("://") {
        return !target.is_empty()
            && matches!(scheme, "http" | "https" | "file" | "ssh" | "ws" | "wss");
    }
    if text.contains("//")
        || text.contains("::")
        || text.contains([
            '*', '?', '{', '}', '(', ')', '[', ']', ';', '=', '<', '>', '"', '\'', '|', '`',
        ])
    {
        return false;
    }
    if matches!(first, "~" | "." | "..") || rest.is_empty() {
        return !first.is_empty();
    }
    if rest.contains('/') {
        // Slash-separated lists of editing tools are common in agent replies.
        return !text.split('/').all(|part| {
            matches!(
                part,
                "code_search" | "read" | "edit" | "write" | "patch" | "grep" | "glob"
            )
        });
    }

    // One slash needs a file extension or a line reference, not just `a/b` or `/mode`.
    rest.rsplit_once('.')
        .is_some_and(|(_, ext)| !ext.is_empty())
        || rest.rsplit_once(':').is_some_and(|(name, lines)| {
            let number = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
            !name.is_empty()
                && match lines.split_once('-') {
                    Some((start, end)) => number(start) && number(end),
                    None => number(lines),
                }
        })
}

pub(super) fn is_unsafe_url_scheme(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    lower.starts_with("javascript:") || lower.starts_with("data:") || lower.starts_with("vbscript:")
}

// ---------------------------------------------------------------------------
// Span helpers & Word Wrapping
// ---------------------------------------------------------------------------

pub(super) fn push_char(spans: &mut Vec<Span>, c: char, style: Style) {
    if let Some(last) = spans.last_mut()
        && last.style == style
    {
        last.push_char(c);
    } else {
        let mut s = String::new();
        s.push(c);
        spans.push(Span::owned(s, style));
    }
}

pub(super) fn push_span(spans: &mut Vec<Span>, text: &str, style: Style) {
    if text.is_empty() {
        return;
    }
    if let Some(last) = spans.last_mut()
        && last.style == style
    {
        last.push_str(text);
    } else {
        spans.push(Span::new(text, style));
    }
}

pub(super) fn spans_width(spans: &[Span]) -> usize {
    spans.iter().map(|s| str_width(&s.text)).sum()
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct SpanPos {
    span_idx: usize,
    byte_idx: usize,
}

pub(super) fn next_span_char(spans: &[Span], pos: &mut SpanPos) -> Option<(char, Style)> {
    while pos.span_idx < spans.len() {
        let sp = &spans[pos.span_idx];
        if pos.byte_idx < sp.text.len() {
            let ch = sp.text[pos.byte_idx..].chars().next()?;
            pos.byte_idx += ch.len_utf8();
            return Some((ch, sp.style));
        }
        pos.span_idx += 1;
        pos.byte_idx = 0;
    }
    None
}

pub(super) fn push_span_range(
    spans: &[Span],
    mut start: SpanPos,
    end: SpanPos,
    out: &mut Vec<Span>,
) {
    while start != end && start.span_idx < spans.len() {
        let sp = &spans[start.span_idx];
        if start.byte_idx >= sp.text.len() {
            start.span_idx += 1;
            start.byte_idx = 0;
            continue;
        }
        let seg_end = if start.span_idx == end.span_idx {
            end.byte_idx
        } else {
            sp.text.len()
        };
        if seg_end > start.byte_idx {
            push_span(out, &sp.text[start.byte_idx..seg_end], sp.style);
        }
        if start.span_idx == end.span_idx {
            break;
        }
        start.span_idx += 1;
        start.byte_idx = 0;
    }
}

/// Style shared by two adjacent styles so separating whitespace does not bleed
/// attributes like link underline or code pill background past a span boundary.
fn shared_style(before: Style, after: Style) -> Style {
    if before == after {
        return before;
    }
    Style {
        fg: if before.fg == after.fg {
            before.fg
        } else {
            Color::Default
        },
        bg: if before.bg == after.bg {
            before.bg
        } else {
            Color::Default
        },
        underline_color: if before.underline_color == after.underline_color {
            before.underline_color
        } else {
            None
        },
        bold: before.bold && after.bold,
        dim: before.dim && after.dim,
        italic: before.italic && after.italic,
        underline: before.underline && after.underline,
        strikethrough: before.strikethrough && after.strikethrough,
        reverse: before.reverse && after.reverse,
    }
}

fn is_inline_code_style(st: Style) -> bool {
    st.bg != Color::Default || (st.fg == Color::Cyan && !st.underline && !st.bold)
}

/// Advance `pos` past any exhausted spans so it points at the next unread byte.
fn normalize_pos(spans: &[Span], mut pos: SpanPos) -> SpanPos {
    while let Some(sp) = spans.get(pos.span_idx) {
        if pos.byte_idx < sp.text.len() {
            return pos;
        }
        pos.span_idx += 1;
        pos.byte_idx = 0;
    }
    pos
}

/// Return the remaining display width of the current span if it fits within `limit`.
/// Stops scanning as soon as width exceeds `limit`.
fn remaining_span_fits(spans: &[Span], start: SpanPos, limit: usize) -> Option<usize> {
    let sp = spans.get(start.span_idx)?;
    let tail = sp.text.get(start.byte_idx..)?;
    let mut w = 0usize;
    for ch in tail.chars() {
        w += char_width(ch);
        if w > limit {
            return None;
        }
    }
    Some(w)
}

pub(super) fn wrap_spans(
    spans: &[Span],
    first_prefix: &[Span],
    cont_prefix: &[Span],
    width: usize,
) -> Vec<Line> {
    let width = width.max(1);
    let first_avail = width.saturating_sub(spans_width(first_prefix)).max(1);
    let cont_avail = width.saturating_sub(spans_width(cont_prefix)).max(1);

    let mut out: Vec<Line> = Vec::new();
    let mut cur: Vec<Span> = first_prefix.to_vec();
    let mut avail = first_avail;
    let mut used = 0usize;
    let mut pending_spaces: Vec<Style> = Vec::new();
    let mut last_word_style: Option<Style> = None;
    let mut checked_code_span: Option<usize> = None;
    let mut pos = SpanPos {
        span_idx: 0,
        byte_idx: 0,
    };

    loop {
        let before = pos;
        let Some((c, st)) = next_span_char(spans, &mut pos) else {
            break;
        };
        if c == ' ' || c == '\t' {
            if used > 0 {
                // Preserve consecutive spaces inside inline code/link spans (Cyan/Blue/Grey/RGB or styled chip bg); collapse prose whitespace.
                if pending_spaces.is_empty()
                    || matches!(
                        st.fg,
                        Color::Cyan | Color::Blue | Color::Grey | Color::Rgb(..)
                    )
                    || st.bg != Color::Default
                {
                    pending_spaces.push(st);
                }
            }
            continue;
        }

        // Scan the word in place over `spans` without allocating a per-word Vec.
        let word_start = normalize_pos(spans, before);
        let word_style = st;
        let mut word_w = char_width(c);
        let word_end = loop {
            let peek_before = pos;
            let Some((nc, _)) = next_span_char(spans, &mut pos) else {
                break pos;
            };
            if nc == ' ' || nc == '\t' {
                pos = peek_before;
                break peek_before;
            }
            word_w += char_width(nc);
        };

        let space_w = if used > 0 { pending_spaces.len() } else { 0 };
        // Keep short inline-code spans together on the next line when the whole span fits.
        // Check each inline-code span at most once (early-stopping at `cont_avail`) to stay O(N).
        let keep_code_together =
            is_inline_code_style(word_style) && checked_code_span != Some(word_start.span_idx) && {
                checked_code_span = Some(word_start.span_idx);
                used > 0
                    && remaining_span_fits(spans, word_start, cont_avail)
                        .is_some_and(|code_w| used + space_w + code_w > avail)
            };
        if used > 0 && (keep_code_together || used + space_w + word_w > avail) {
            out.push(Line(std::mem::replace(&mut cur, cont_prefix.to_vec())));
            avail = cont_avail;
            used = 0;
            pending_spaces.clear();
            last_word_style = None;
        }
        if used > 0 && !pending_spaces.is_empty() {
            let prev = last_word_style.unwrap_or(word_style);
            for sp_style in pending_spaces.drain(..) {
                let sep_style = shared_style(shared_style(prev, sp_style), word_style);
                push_char(&mut cur, ' ', sep_style);
                used += 1;
            }
        } else {
            pending_spaces.clear();
        }
        if used + word_w <= avail {
            push_span_range(spans, word_start, word_end, &mut cur);
            used += word_w;
        } else {
            let mut p = word_start;
            while p != word_end {
                let Some((wc, wst)) = next_span_char(spans, &mut p) else {
                    break;
                };
                let w = char_width(wc);
                if used > 0 && used + w > avail {
                    out.push(Line(std::mem::replace(&mut cur, cont_prefix.to_vec())));
                    avail = cont_avail;
                    used = 0;
                }
                push_char(&mut cur, wc, wst);
                used += w;
            }
        }
        last_word_style = Some(word_style);
    }

    out.push(Line(cur));
    out
}
