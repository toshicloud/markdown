//! GFM callout/alert detection and themed rendering (`> [!NOTE]`, `[!TIP]`, etc.).

use super::{InlineCodeStyle, render_raw_with_context};
use crate::inline::{push_span, wrap_spans};
use crate::parse::{parse_blockquote, strip_blockquote_prefixes, strip_up_to_3_spaces};
use crate::types::{Color, Line, Span, Style};

/// The five standard GitHub alert callout kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CalloutKind {
    Note,
    Tip,
    Important,
    Warning,
    Caution,
}

impl CalloutKind {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Note => "Note",
            Self::Tip => "Tip",
            Self::Important => "Important",
            Self::Warning => "Warning",
            Self::Caution => "Caution",
        }
    }

    pub(super) fn accent(self) -> Color {
        match self {
            Self::Note => Color::Cyan,
            Self::Tip => Color::Green,
            Self::Important => Color::Magenta,
            Self::Warning => Color::Yellow,
            Self::Caution => Color::Red,
        }
    }
}

/// Parse a leading `[!KIND]` marker and optional inline title from a blockquote's inner line.
/// Unknown alert tags return `None` so they degrade to ordinary blockquotes.
pub(super) fn parse_callout_marker(inner: &str) -> Option<(CalloutKind, Option<&str>)> {
    let trimmed = inner.trim_start();
    let rest = trimmed.strip_prefix("[!")?;
    let close = rest.find(']')?;
    let tag = &rest[..close];
    let kind = if tag.eq_ignore_ascii_case("NOTE") {
        CalloutKind::Note
    } else if tag.eq_ignore_ascii_case("TIP") {
        CalloutKind::Tip
    } else if tag.eq_ignore_ascii_case("IMPORTANT") {
        CalloutKind::Important
    } else if tag.eq_ignore_ascii_case("WARNING") {
        CalloutKind::Warning
    } else if tag.eq_ignore_ascii_case("CAUTION") {
        CalloutKind::Caution
    } else {
        return None;
    };
    let after = rest[close + 1..].trim();
    let title = (!after.is_empty()).then_some(after);
    Some((kind, title))
}

/// Render a GFM callout header and its collected blockquote body lines with a themed `▌ ` bar.
pub(super) fn render_callout(
    kind: CalloutKind,
    custom_title: Option<&str>,
    depth: usize,
    body_lines: &[(&str, usize, usize, bool)],
    width: usize,
    inline_code: InlineCodeStyle,
    out: &mut Vec<Line>,
) {
    let grey = Style::fg(Color::Grey);
    let bar_style = Style::fg(kind.accent());
    let mut prefix: Vec<Span> = Vec::with_capacity(2);
    if depth > 1 {
        prefix.push(Span::owned("▎ ".repeat(depth - 1), grey));
    }
    prefix.push(Span::borrowed("▌ ", bar_style));
    let prefix_w = prefix
        .iter()
        .map(|s| crate::types::str_width(&s.text))
        .sum::<usize>();

    let mut header_spans = Vec::new();
    push_span(&mut header_spans, kind.label(), bar_style.bold());
    if let Some(title) = custom_title {
        push_span(&mut header_spans, " · ", grey);
        push_span(&mut header_spans, title, Style::default().bold());
    }
    out.extend(wrap_spans(&header_spans, &prefix, &prefix, width));

    if body_lines.is_empty() {
        return;
    }

    let mut inner_src = String::new();
    for &(line, _, _, has_nl) in body_lines {
        if let Some(stripped) = strip_blockquote_prefixes(line, depth) {
            inner_src.push_str(stripped);
        } else if let Some((_, fallback)) = parse_blockquote(line) {
            inner_src.push_str(fallback);
        } else {
            inner_src.push_str(line);
        }
        if has_nl {
            inner_src.push('\n');
        }
    }

    let inner_width = width.saturating_sub(prefix_w).max(1);
    let mut body_out = Vec::new();
    let _ = render_raw_with_context(&inner_src, inner_width, None, inline_code, &mut body_out);
    while super::is_blank_line(body_out.last()) {
        body_out.pop();
    }
    for mut line in body_out {
        let mut prefixed = Vec::with_capacity(prefix.len() + line.0.len());
        prefixed.extend(prefix.iter().cloned());
        prefixed.append(&mut line.0);
        out.push(Line(prefixed));
    }
}
/// Try to parse and render a GFM callout starting at `lines[i]`, returning the next index.
pub(super) fn try_render_callout(
    lines: &[(&str, usize, usize, bool)],
    i: usize,
    depth: usize,
    inner: &str,
    width: usize,
    inline_code: InlineCodeStyle,
    out: &mut Vec<Line>,
) -> Option<usize> {
    let (kind, custom_title) = parse_callout_marker(inner)?;
    let mut j = i + 1;
    while j < lines.len() && parse_blockquote(lines[j].0).is_some_and(|(d, _)| d >= depth) {
        j += 1;
    }
    render_callout(
        kind,
        custom_title,
        depth,
        &lines[i + 1..j],
        width,
        inline_code,
        out,
    );
    Some(j)
}

/// For a blockquote starting with a GFM callout marker, return how many lines after the header
/// belong to the callout before a non-blockquote terminator (`Some(Some(n))`), or `Some(None)` if
/// the callout runs through EOF without a terminator. Returns `None` for non-callout blockquotes.
pub(crate) fn callout_body_len<'a>(
    inner: &str,
    rest: impl Iterator<Item = &'a str>,
    depth: usize,
) -> Option<Option<usize>> {
    parse_callout_marker(inner)?;
    let mut rest = rest;
    Some(rest.position(|line| parse_blockquote(line).is_none_or(|(d, _)| d < depth)))
}

/// Tracks active GFM callouts inside `render_cmark_block` (used when documents contain
/// reference link definitions so callouts resolve document-scoped links too).
#[derive(Default)]
pub(super) struct CmarkCallout {
    stack: Vec<Option<CalloutKind>>,
    active_callouts: usize,
    skip_until: Option<usize>,
}

impl CmarkCallout {
    pub(super) fn on_bq_start(
        &mut self,
        text: &str,
        range: &std::ops::Range<usize>,
        width: usize,
        out: &mut Vec<Line>,
    ) -> Option<Style> {
        // O(1) fast path: check only the immediate marker at `range.start` so deeply nested
        // blockquotes never rescan the line backward/forward per nesting level.
        let Some(slice) = text.get(range.start..) else {
            self.stack.push(None);
            return None;
        };
        let Some(after_gt) = strip_up_to_3_spaces(slice).strip_prefix('>') else {
            self.stack.push(None);
            return None;
        };
        let after_marker =
            strip_up_to_3_spaces(after_gt.strip_prefix([' ', '\t']).unwrap_or(after_gt));
        if !after_marker.starts_with("[!") {
            self.stack.push(None);
            return None;
        }
        let marker_offset = text.len() - after_marker.len();
        let line_end = after_marker
            .find('\n')
            .map_or(text.len(), |p| marker_offset + p);
        let candidate = text[marker_offset..line_end]
            .strip_suffix('\r')
            .unwrap_or(&text[marker_offset..line_end]);
        let Some((kind, custom_title)) = parse_callout_marker(candidate) else {
            self.stack.push(None);
            return None;
        };
        self.stack.push(Some(kind));
        self.active_callouts += 1;
        let prefix = self.prefix(self.stack.len());
        let grey = Style::fg(Color::Grey);
        let bar_style = Style::fg(kind.accent());
        let mut header_spans = Vec::new();
        push_span(&mut header_spans, kind.label(), bar_style.bold());
        if let Some(title) = custom_title {
            push_span(&mut header_spans, " · ", grey);
            push_span(&mut header_spans, title, Style::default().bold());
        }
        out.extend(wrap_spans(&header_spans, &prefix, &prefix, width));
        self.skip_until = Some(line_end);
        Some(Style::default())
    }

    pub(super) fn on_bq_end(&mut self) {
        if matches!(self.stack.pop(), Some(Some(_))) {
            self.active_callouts = self.active_callouts.saturating_sub(1);
        }
        self.skip_until = None;
    }

    pub(super) fn skip_event(
        &mut self,
        event: &pulldown_cmark::Event<'_>,
        range: &std::ops::Range<usize>,
    ) -> bool {
        use pulldown_cmark::{Event, Tag, TagEnd};
        let Some(until) = self.skip_until else {
            return false;
        };
        if matches!(event, Event::Start(Tag::Paragraph)) {
            return false;
        }
        if matches!(event, Event::End(TagEnd::Paragraph)) && range.start < until {
            self.skip_until = None;
            return false;
        }
        if matches!(event, Event::SoftBreak | Event::HardBreak) && range.start <= until {
            self.skip_until = None;
            return true;
        }
        if range.start < until {
            return true;
        }
        self.skip_until = None;
        false
    }

    pub(super) fn prefix(&self, depth: usize) -> Vec<Span> {
        let grey = Style::fg(Color::Grey);
        if self.active_callouts == 0 {
            return vec![Span::owned("▎ ".repeat(depth), grey)];
        }
        let mut spans = Vec::with_capacity(depth.max(1));
        for level in 0..depth {
            if let Some(Some(kind)) = self.stack.get(level) {
                spans.push(Span::borrowed("▌ ", Style::fg(kind.accent())));
            } else {
                spans.push(Span::borrowed("▎ ", grey));
            }
        }
        spans
    }
}
