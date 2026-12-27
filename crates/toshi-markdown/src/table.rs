use pulldown_cmark::Alignment;

use super::inline::{push_span, spans_width, wrap_spans};
use super::parse::{
    is_fence_close, is_horizontal_rule, parse_blockquote, parse_fence_open, parse_heading,
    parse_ordered_list, parse_unordered_list, strip_blockquote_prefixes,
};
use crate::types::{Color, Line, Span, Style};

// ---------------------------------------------------------------------------
// Block boundaries, shared by the block renderer and the streaming cache
// ---------------------------------------------------------------------------

/// Whether `line` opens a block that ends any table or paragraph above it.
fn opens_block(line: &str) -> bool {
    parse_fence_open(line).is_some()
        || is_horizontal_rule(line)
        || parse_heading(line).is_some()
        || parse_blockquote(line).is_some()
}

/// Whether `line` ends the paragraph gathered before it: a blank line, the opener of another
/// block, or a table header whose delimiter row is `next`.
pub(super) fn interrupts_paragraph(line: &str, next: Option<&str>) -> bool {
    line.trim().is_empty()
        || opens_block(line)
        || parse_unordered_list(line)
        || parse_ordered_list(line).is_some()
        || next.is_some_and(|sep| parse_table_header(line, sep).is_some())
}

/// How many of `rows`, the lines after a table's delimiter row, the table takes. `None` when it
/// runs through the last one, so a later row could still join it.
pub(super) fn table_body_len<'a>(mut rows: impl Iterator<Item = &'a str>) -> Option<usize> {
    rows.position(|row| !row.contains('|') || opens_block(row))
}

/// How many of `rest`, the lines after a fence opener, the code block takes, its closing fence
/// included. `None` when the fence is never closed.
pub(super) fn fence_body_len<'a>(
    mut rest: impl Iterator<Item = &'a str>,
    fence_ch: char,
    fence_len: usize,
) -> Option<usize> {
    rest.position(|line| is_fence_close(line, fence_ch, fence_len))
        .map(|idx| idx + 1)
}

/// [`fence_body_len`] for a fence inside a blockquote `depth` deep: the block ends after its
/// closing fence or before the first line that leaves the quote. `None` when neither comes.
pub(super) fn quoted_fence_body_len<'a>(
    rest: impl Iterator<Item = &'a str>,
    depth: usize,
    fence_ch: char,
    fence_len: usize,
) -> Option<usize> {
    for (idx, line) in rest.enumerate() {
        let Some(inner) = strip_blockquote_prefixes(line, depth) else {
            return Some(idx);
        };
        if is_fence_close(inner, fence_ch, fence_len) {
            return Some(idx + 1);
        }
    }
    None
}

// ---------------------------------------------------------------------------
// GFM Pipe Tables
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Align {
    Left,
    Center,
    Right,
}

pub(super) fn split_table_row(line: &str) -> Vec<String> {
    let trimmed = line.trim();
    let inner = trimmed.strip_prefix('|').unwrap_or(trimmed);
    let inner = if inner.ends_with('|') && !inner.ends_with("\\|") {
        &inner[..inner.len() - 1]
    } else {
        inner
    };

    let mut cells = Vec::new();
    let mut current = String::new();
    let mut chars = inner.chars().peekable();
    let mut in_code = false;

    while let Some(c) = chars.next() {
        if c == '\\' && !in_code {
            if let Some(&'|') = chars.peek() {
                chars.next();
                current.push('|');
                continue;
            }
            current.push(c);
            continue;
        }
        if c == '`' {
            in_code = !in_code;
            current.push(c);
            continue;
        }
        if c == '|' && !in_code {
            cells.push(current.trim().to_owned());
            current.clear();
            continue;
        }
        current.push(c);
    }
    cells.push(current.trim().to_owned());
    cells
}

pub(super) fn parse_table_header(
    header_line: &str,
    sep_line: &str,
) -> Option<(Vec<String>, Vec<Align>)> {
    if !header_line.contains('|') || !sep_line.contains('|') {
        return None;
    }
    let headers = split_table_row(header_line);
    let seps = split_table_row(sep_line);
    if headers.is_empty() || headers.len() != seps.len() {
        return None;
    }
    let mut aligns = Vec::with_capacity(seps.len());
    for cell in &seps {
        let s = cell.trim();
        if s.is_empty() {
            return None;
        }
        let left_colon = s.starts_with(':');
        let right_colon = s.ends_with(':');
        let core = s.trim_start_matches(':').trim_end_matches(':');
        if core.is_empty() || !core.bytes().all(|b| b == b'-') {
            return None;
        }
        let align = match (left_colon, right_colon) {
            (true, true) => Align::Center,
            (false, true) => Align::Right,
            _ => Align::Left,
        };
        aligns.push(align);
    }
    Some((headers, aligns))
}

const WORD: usize = 12;

fn cell_longest_word(spans: &[Span]) -> usize {
    let mut best = 1usize;
    for sp in spans {
        for word in sp.text.split(' ') {
            best = best.max(crate::types::str_width(word));
        }
    }
    best
}

fn compute_column_widths(
    header_parsed: &[Vec<Span>],
    body_parsed: &[Vec<Vec<Span>>],
    cols: usize,
    budget: usize,
) -> Option<Vec<usize>> {
    let mut most = vec![1usize; cols];
    let mut least = vec![1usize; cols];
    for (c, spans) in header_parsed.iter().take(cols).enumerate() {
        most[c] = most[c].max(spans_width(spans));
        least[c] = least[c].max(cell_longest_word(spans));
    }
    for row in body_parsed {
        for (c, spans) in row.iter().take(cols).enumerate() {
            most[c] = most[c].max(spans_width(spans));
            least[c] = least[c].max(cell_longest_word(spans));
        }
    }
    if most.iter().sum::<usize>() <= budget {
        return Some(most);
    }
    let min_words: Vec<usize> = least.iter().map(|&w| w.min(WORD)).collect();
    if min_words.iter().sum::<usize>() > budget {
        return None;
    }
    let fit_whole_words = least.iter().sum::<usize>() <= budget;
    let base: &[usize] = if fit_whole_words { &least } else { &min_words };
    let target: &[usize] = if fit_whole_words { &most } else { &least };
    let more = |idx: usize| target[idx].saturating_sub(base[idx]);
    let base_sum: usize = base.iter().sum();
    let spare = budget.saturating_sub(base_sum);
    let wanted: usize = (0..cols).map(more).sum::<usize>().max(1);
    let mut out: Vec<usize> = (0..cols)
        .map(|idx| base[idx] + (more(idx) * spare) / wanted)
        .collect();
    let mut left = budget.saturating_sub(out.iter().sum::<usize>());
    while left > 0 {
        let before = left;
        for (col_w, &max_w) in out.iter_mut().zip(most.iter()) {
            if left > 0 && *col_w < max_w {
                *col_w += 1;
                left -= 1;
            }
        }
        if left == before {
            break;
        }
    }
    Some(out)
}

fn render_table_records(
    header_parsed: &[Vec<Span>],
    body_parsed: &[Vec<Vec<Span>>],
    cols: usize,
    width: usize,
    out: &mut Vec<Line>,
) {
    let dim = Style::fg(Color::Grey).dim();
    let cont_prefix: Vec<Span> = if width > 2 * WORD {
        vec![Span::borrowed("  ", Style::default())]
    } else {
        Vec::new()
    };

    if body_parsed.is_empty() {
        for name in header_parsed.iter().take(cols) {
            let mut line_spans = Vec::new();
            for sp in name {
                push_span(&mut line_spans, &sp.text, sp.style.bold());
            }
            out.extend(wrap_spans(&line_spans, &[], &cont_prefix, width));
        }
        return;
    }

    for (row_idx, row) in body_parsed.iter().enumerate() {
        if row_idx > 0 {
            out.push(Line::default());
        }
        for c in 0..cols {
            let mut line_spans = Vec::new();
            if let Some(name) = header_parsed.get(c) {
                for sp in name {
                    push_span(&mut line_spans, &sp.text, sp.style.bold());
                }
                if !line_spans.is_empty() {
                    push_span(&mut line_spans, ": ", dim);
                }
            }
            let cell = row.get(c).map(Vec::as_slice).unwrap_or(&[]);
            if cell.is_empty() || cell.iter().all(|s| s.text.is_empty()) {
                push_span(&mut line_spans, "–", dim);
            } else {
                for sp in cell {
                    push_span(&mut line_spans, &sp.text, sp.style);
                }
            }
            out.extend(wrap_spans(&line_spans, &[], &cont_prefix, width));
        }
    }
}

pub(super) fn render_table_parsed(
    header_parsed: &[Vec<Span>],
    aligns: &[Alignment],
    body_parsed: &[Vec<Vec<Span>>],
    width: usize,
    out: &mut Vec<Line>,
) {
    let cols = header_parsed.len();
    if cols == 0 {
        return;
    }
    let aligns: Vec<Align> = (0..cols)
        .map(
            |i| match aligns.get(i).copied().unwrap_or(Alignment::None) {
                Alignment::Center => Align::Center,
                Alignment::Right => Align::Right,
                Alignment::Left | Alignment::None => Align::Left,
            },
        )
        .collect();
    // Overhead: `│ ` + ` ` per column (3) plus trailing `│` (1).
    let border_overhead = cols * 3 + 1;
    let col_widths = (width > cols * 4)
        .then(|| compute_column_widths(header_parsed, body_parsed, cols, width - border_overhead))
        .flatten();
    let Some(col_widths) = col_widths else {
        render_table_records(header_parsed, body_parsed, cols, width, out);
        return;
    };

    let border = Style::fg(Color::Grey);
    out.push(table_rule(&col_widths, '┌', '┬', '┐', border));
    render_table_row(header_parsed, &aligns, &col_widths, border, out);
    out.push(table_rule(&col_widths, '├', '┼', '┤', border));

    let wrapped_rows: Vec<Vec<Vec<Line>>> = body_parsed
        .iter()
        .map(|row| {
            (0..cols)
                .map(|c| {
                    let spans = row.get(c).map(Vec::as_slice).unwrap_or(&[]);
                    wrap_spans(spans, &[], &[], col_widths[c])
                })
                .collect()
        })
        .collect();
    // Single-line rows need no body dividers; show dividers when any body cell wraps.
    let ruled = wrapped_rows
        .iter()
        .any(|row| row.iter().any(|cell| cell.len() > 1));
    let last_idx = wrapped_rows.len().saturating_sub(1);
    for (idx, wrapped) in wrapped_rows.iter().enumerate() {
        emit_wrapped_table_row(wrapped, &aligns, &col_widths, border, out);
        if ruled && idx < last_idx {
            out.push(table_rule(&col_widths, '├', '┼', '┤', border));
        }
    }
    out.push(table_rule(&col_widths, '└', '┴', '┘', border));
}

pub(super) fn table_rule(
    col_widths: &[usize],
    left: char,
    mid: char,
    right: char,
    style: Style,
) -> Line {
    let mut s = String::new();
    s.push(left);
    for (idx, &w) in col_widths.iter().enumerate() {
        if idx > 0 {
            s.push(mid);
        }
        for _ in 0..(w + 2) {
            s.push('─');
        }
    }
    s.push(right);
    Line::owned_styled(s, style)
}

pub(super) fn render_table_row(
    cells: &[Vec<Span>],
    aligns: &[Align],
    col_widths: &[usize],
    border: Style,
    out: &mut Vec<Line>,
) {
    let wrapped: Vec<Vec<Line>> = cells
        .iter()
        .enumerate()
        .map(|(c, spans)| wrap_spans(spans, &[], &[], col_widths[c]))
        .collect();
    emit_wrapped_table_row(&wrapped, aligns, col_widths, border, out);
}

fn emit_wrapped_table_row(
    wrapped: &[Vec<Line>],
    aligns: &[Align],
    col_widths: &[usize],
    border: Style,
    out: &mut Vec<Line>,
) {
    let height = wrapped.iter().map(Vec::len).max().unwrap_or(1).max(1);

    for r in 0..height {
        let mut line_spans: Vec<Span> = Vec::new();
        push_span(&mut line_spans, "│", border);
        for (c, cell_lines) in wrapped.iter().enumerate() {
            let col_w = col_widths[c];
            let cell_line = cell_lines.get(r);
            let used = cell_line.map_or(0, Line::width);
            let pad = col_w.saturating_sub(used);
            let (left_pad, right_pad) = match aligns[c] {
                Align::Left => (0, pad),
                Align::Right => (pad, 0),
                Align::Center => (pad / 2, pad - pad / 2),
            };
            push_span(&mut line_spans, &" ".repeat(1 + left_pad), Style::default());
            if let Some(cl) = cell_line {
                for sp in &cl.0 {
                    push_span(&mut line_spans, &sp.text, sp.style);
                }
            }
            push_span(
                &mut line_spans,
                &" ".repeat(right_pad + 1),
                Style::default(),
            );
            push_span(&mut line_spans, "│", border);
        }
        out.push(Line(line_spans));
    }
}
