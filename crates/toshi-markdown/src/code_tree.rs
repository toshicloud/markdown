//! Rendering for ```` ```tree ```` directory layout fences.

use std::borrow::Cow;

use super::super::inline::push_span;
use super::TAB_WIDTH;
use crate::types::{Color, Span, Style, char_width, str_width};

/// Whether a fenced code block info language token selects the tree layout renderer.
pub(super) fn is_tree_fence(lang: &str) -> bool {
    lang.eq_ignore_ascii_case("tree")
}

struct TreeLine {
    guide: String,
    name: String,
    is_dir: bool,
    comment: Option<String>,
    /// Original spacing between name and comment for narrow fallback.
    raw_gap: String,
}

fn is_guide_char(c: char) -> bool {
    matches!(c, '│' | '├' | '└' | '─' | ' ' | '\t')
}

/// `text` with each tab filled with spaces up to the next tab stop.
fn expand_tabs(text: &str) -> Cow<'_, str> {
    if !text.contains('\t') {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len() + TAB_WIDTH);
    let mut col = 0usize;
    for c in text.chars() {
        if c == '\t' {
            let pad = TAB_WIDTH - col % TAB_WIDTH;
            out.extend(std::iter::repeat_n(' ', pad));
            col += pad;
        } else {
            out.push(c);
            col += char_width(c);
        }
    }
    Cow::Owned(out)
}

fn parse_tree_line(raw: &str) -> TreeLine {
    let expanded = expand_tabs(raw);
    let s = expanded.as_ref();
    let split = s
        .char_indices()
        .find(|&(_, c)| !is_guide_char(c))
        .map_or(s.len(), |(idx, _)| idx);
    let guide = s[..split].to_owned();
    let body = &s[split..];

    // Locate an inline `# comment` preceded by whitespace.
    let comment_at = body
        .match_indices('#')
        .find_map(|(pos, _)| (pos > 0 && body[..pos].ends_with([' ', '\t'])).then_some(pos));

    let (name_raw, raw_gap, comment) = if let Some(pos) = comment_at {
        let before = &body[..pos];
        let trimmed = before.trim_end_matches([' ', '\t']);
        let gap = &before[trimmed.len()..];
        (trimmed, gap.to_owned(), Some(body[pos..].to_owned()))
    } else {
        (body, String::new(), None)
    };

    let name_trimmed = name_raw.trim_end();
    let is_dir = name_trimmed.ends_with('/') && !name_trimmed.is_empty();
    TreeLine {
        guide,
        name: name_raw.to_owned(),
        is_dir,
        comment,
        raw_gap,
    }
}

/// Produce styled lines for a ` ```tree ` fence, right-aligning `# comments` when width permits.
pub(super) fn render_tree_lines(lines: &[Cow<'_, str>], avail: usize) -> Vec<Vec<Span>> {
    let parsed: Vec<TreeLine> = lines.iter().map(|l| parse_tree_line(l)).collect();
    let dim = Style::fg(Color::Grey).dim();
    let dir_style = Style::default().bold();
    let plain = Style::default();

    let mut name_col = 0usize;
    let mut widest_comment = 0usize;
    let mut has_comment = false;
    for row in &parsed {
        if let Some(cmt) = &row.comment {
            has_comment = true;
            name_col = name_col.max(str_width(&row.guide) + str_width(&row.name));
            widest_comment = widest_comment.max(str_width(cmt));
        }
    }
    let aligned = has_comment && name_col + 2 + widest_comment <= avail;

    let mut out = Vec::with_capacity(parsed.len());
    for row in parsed {
        let mut spans = Vec::new();
        if !row.guide.is_empty() {
            push_span(&mut spans, &row.guide, dim);
        }
        if !row.name.is_empty() {
            push_span(
                &mut spans,
                &row.name,
                if row.is_dir { dir_style } else { plain },
            );
        }
        if let Some(cmt) = row.comment {
            let line_w = str_width(&row.guide) + str_width(&row.name);
            let gap = if aligned {
                " ".repeat(name_col.saturating_sub(line_w) + 2)
            } else {
                row.raw_gap
            };
            if !gap.is_empty() {
                push_span(&mut spans, &gap, plain);
            }
            push_span(&mut spans, &cmt, dim);
        }
        out.push(spans);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_expand_to_the_next_stop() {
        assert_eq!(expand_tabs("a\tb"), "a   b");
        assert_eq!(expand_tabs("abcd\te"), "abcd    e");
        assert_eq!(expand_tabs("世\tx"), "世  x");
        assert!(matches!(expand_tabs("ab"), Cow::Borrowed(_)));
    }
}
