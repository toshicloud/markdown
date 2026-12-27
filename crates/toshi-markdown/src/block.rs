use std::borrow::Cow;

use pulldown_cmark::{Alignment, CodeBlockKind, Event, Parser, Tag, TagEnd};

use super::badges::{BadgeTheme, flush_prose, maybe_push_code_badge, maybe_replace_pr_link};
use super::code::render_code_block_with_title;
use super::file_icons;
use super::inline::{is_path_or_url, is_unsafe_url_scheme, push_span, truncate_str, wrap_spans};
use super::markdown_options;
use super::parse::{
    fenced_block_closed, heading_level_num, heading_style, is_horizontal_rule, leading_spaces_at,
    list_item_hang, parse_blockquote, parse_fence_open, parse_fence_title, parse_heading,
    strip_blockquote_prefixes, strip_fence_indent,
};
use super::ref_def;
use super::table::{
    fence_body_len, interrupts_paragraph, parse_table_header, quoted_fence_body_len,
    render_table_parsed, table_body_len,
};
use crate::types::Palette;
use crate::types::{Color, Line, Span, Style, sanitize_terminal_text};

/// Palette colors for inline code, links, headings, and branch/PR badges. The default is generic ANSI colors.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct InlineCodeStyle {
    palette_fg: Option<Color>,
    link_fg: Option<Color>,
    bg: Color,
    heading_fg: Option<Color>,
    badge_theme: Option<BadgeTheme>,
}

impl InlineCodeStyle {
    pub(super) fn from_palette(palette: &Palette) -> Self {
        Self {
            palette_fg: Some(palette.inline_code_fg),
            link_fg: Some(palette.link_fg),
            bg: palette.inline_code_bg,
            heading_fg: Some(palette.heading_fg),
            badge_theme: Some(BadgeTheme::from_palette(palette)),
        }
    }
}

mod callout;
pub(super) use callout::callout_body_len;
mod list;
pub(super) use list::{ListState, PendingListItem};

pub(super) struct TableBuilder {
    aligns: Vec<Alignment>,
    in_head: bool,
    header: Vec<Vec<Span>>,
    rows: Vec<Vec<Vec<Span>>>,
    current_row: Vec<Vec<Span>>,
    current_cell: Vec<Span>,
}

pub(super) struct LinkFrame {
    dest_url: String,
    label_start: usize,
}

#[cfg(test)]
pub(super) fn render_raw(text: &str, width: usize, out: &mut Vec<Line>) {
    let _ = render_raw_with_context(text, width, None, InlineCodeStyle::default(), out);
}

pub(super) fn render_raw_with_context(
    text: &str,
    width: usize,
    initial_list_hang: Option<usize>,
    inline_code: InlineCodeStyle,
    out: &mut Vec<Line>,
) -> Option<usize> {
    // Definitions are document-scoped: parsing isolated paragraphs cannot
    // resolve a link whose definition arrived after an earlier blank line.
    if ref_def::has_candidate(text) && ref_def::has_reference_definitions(text) {
        render_cmark_block(text, 0, 0, width, inline_code, out);
        return None;
    }
    let lines = split_lines_with_ranges(text);
    let m = lines.len();
    let mut i = 0;
    let mut active_list_hang = initial_list_hang;

    while i < m {
        let (line, start, end, _) = lines[i];

        // 1. Blank line: preserve a single blank line between blocks.
        if line.trim().is_empty() {
            if !out.is_empty() && !is_blank_line(out.last()) {
                out.push(Line::default());
            }
            active_list_hang = None;
            i += 1;
            continue;
        }

        // 2. Fenced code block (```lang or ~~~lang).
        if let Some((_, fch, flen, _)) = parse_fence_open(line) {
            let rest = lines[i + 1..].iter().map(|l| l.0);
            let j = fence_body_len(rest, fch, flen).map_or(m, |n| i + 1 + n);
            let block_end = lines[j - 1].2;
            render_cmark_block(&text[start..block_end], 0, 0, width, inline_code, out);
            active_list_hang = None;
            i = j;
            continue;
        }

        // 3. Horizontal rule (---, ***, ___).
        if is_horizontal_rule(line) {
            render_cmark_block(&text[start..end], 0, 0, width, inline_code, out);
            active_list_hang = None;
            i += 1;
            continue;
        }

        // 4. ATX heading (# .. ######).
        if parse_heading(line).is_some() {
            render_cmark_block(&text[start..end], 0, 0, width, inline_code, out);
            if !out.is_empty() && !is_blank_line(out.last()) {
                out.push(Line::default());
            }
            active_list_hang = None;
            i += 1;
            continue;
        }

        // 5. GFM pipe table.
        if i + 1 < m && parse_table_header(line, lines[i + 1].0).is_some() {
            let rows = lines[i + 2..].iter().map(|l| l.0);
            let j = table_body_len(rows).map_or(m, |n| i + 2 + n);
            let block_end = lines[j - 1].2;
            render_cmark_block(&text[start..block_end], 0, 0, width, inline_code, out);
            active_list_hang = None;
            i = j;
            continue;
        }

        // 6. Blockquote (> ...), including fenced code blocks inside blockquotes and empty `>` separators.
        if let Some((depth, inner)) = parse_blockquote(line) {
            active_list_hang = None;
            if let Some(j) =
                callout::try_render_callout(&lines, i, depth, inner, width, inline_code, out)
            {
                i = j;
                continue;
            }
            if let Some((_, fch, flen, _)) = parse_fence_open(inner) {
                let rest = lines[i + 1..].iter().map(|l| l.0);
                let j = quoted_fence_body_len(rest, depth, fch, flen).map_or(m, |n| i + 1 + n);
                let block_end = lines[j - 1].2;
                render_cmark_block(&text[start..block_end], 0, 0, width, inline_code, out);
                i = j;
                continue;
            }
            if inner.trim().is_empty() {
                out.push(Line::owned_styled(
                    truncate_str(&"▎ ".repeat(depth), width),
                    Style::fg(Color::Grey),
                ));
                i += 1;
                continue;
            }
            render_cmark_block(&text[start..end], 0, 0, width, inline_code, out);
            i += 1;
            continue;
        }

        // 7-8. Single-line unordered / task / ordered list item.
        // Strip leading indentation before feeding to pulldown-cmark so deeply nested items
        // (>= 4 spaces) are never misclassified as indented code blocks when rendered standalone.
        if let Some(hang) = list_item_hang(line) {
            let indent = line.bytes().take_while(|&b| b == b' ').count();
            let base_level = indent / 2;
            let trimmed_start = start + indent;
            render_cmark_block(
                &text[trimmed_start..end],
                base_level,
                0,
                width,
                inline_code,
                out,
            );
            active_list_hang = Some(hang);
            i += 1;
            continue;
        }

        // 9. Paragraph (or indented continuation of a preceding list item): gather consecutive
        //    plain lines until a blank line or another block.
        let lead_spaces = line.bytes().take_while(|&b| b == b' ').count();
        let cont_hang = if lead_spaces >= 2 {
            active_list_hang
        } else {
            None
        };
        let mut j = i + 1;
        while j < m {
            let l = lines[j].0;
            if interrupts_paragraph(l, lines.get(j + 1).map(|next| next.0)) {
                break;
            }
            if cont_hang.is_some() && l.bytes().take_while(|&b| b == b' ').count() < 2 {
                break;
            }
            j += 1;
        }
        if let Some(hang) = cont_hang {
            let mut dedented = String::new();
            for &(l, _, _, has_nl) in &lines[i..j] {
                dedented.push_str(l.trim_start_matches(' '));
                if has_nl {
                    dedented.push('\n');
                }
            }
            render_cmark_block(&dedented, 0, hang, width, inline_code, out);
        } else {
            active_list_hang = None;
            let block_end = lines[j - 1].2;
            render_cmark_block(&text[start..block_end], 0, 0, width, inline_code, out);
        }
        i = j;
    }

    active_list_hang
}

mod lines;
pub(super) use lines::split_lines_with_ranges;

pub(super) fn render_cmark_block(
    text: &str,
    base_list_level: usize,
    base_cont_indent: usize,
    width: usize,
    inline_code: InlineCodeStyle,
    out: &mut Vec<Line>,
) {
    let parser = Parser::new_ext(text, markdown_options()).into_offset_iter();

    let mut style_stack: Vec<Style> = vec![Style::default()];
    let mut inline_buf: Vec<Span> = Vec::new();
    let mut link_stack: Vec<LinkFrame> = Vec::new();

    let mut blockquote_depth: usize = 0;
    let mut heading_depth: usize = 0;
    let mut list_stack: Vec<ListState> = Vec::new();
    let mut item_stack: Vec<PendingListItem> = Vec::new();
    let mut in_code_block: Option<(String, Option<String>, String, bool)> = None;
    let mut table: Option<TableBuilder> = None;
    let mut pending_text = String::new();
    let mut callout_ctx = callout::CmarkCallout::default();

    let marker_fg = inline_code.palette_fg.unwrap_or(Color::Cyan);
    let flush_inline = |inline_buf: &mut Vec<Span>,
                        blockquote_depth: usize,
                        item_stack: &mut [PendingListItem],
                        callout_ctx: &callout::CmarkCallout,
                        out: &mut Vec<Line>| {
        if inline_buf.is_empty() {
            return;
        }
        let spans = std::mem::take(inline_buf);
        if let Some(item) = item_stack.last_mut() {
            let (first, cont) = item.prefixes(blockquote_depth, marker_fg);
            if !item.emitted {
                item.emitted = true;
                out.extend(wrap_spans(&spans, &first, &cont, width));
            } else {
                out.extend(wrap_spans(&spans, &cont, &cont, width));
            }
        } else if blockquote_depth > 0 {
            let prefix = callout_ctx.prefix(blockquote_depth);
            out.extend(wrap_spans(&spans, &prefix, &prefix, width));
        } else if base_cont_indent > 0 {
            let prefix = vec![Span::owned(" ".repeat(base_cont_indent), Style::default())];
            out.extend(wrap_spans(&spans, &prefix, &prefix, width));
        } else {
            out.extend(wrap_spans(&spans, &[], &[], width));
        }
    };

    let mut gaps = lines::BlockGaps::default();
    for (event, range) in parser {
        if callout_ctx.skip_event(&event, &range) {
            continue;
        }
        if gaps.before(text, &event, &range) && !out.is_empty() && !is_blank_line(out.last()) {
            out.push(Line::default());
        }
        if !matches!(event, Event::Text(_)) && !pending_text.is_empty() {
            flush_prose(
                &mut pending_text,
                active_span_buf(&mut inline_buf, &mut table),
                *style_stack.last().unwrap_or(&Style::default()),
                inline_code.link_fg,
                inline_code.badge_theme,
            );
        }
        match event {
            Event::Start(tag) => match tag {
                Tag::Paragraph => {}
                Tag::Heading { level, .. } => {
                    heading_depth += 1;
                    let lvl = heading_level_num(level);
                    let style = inline_code
                        .heading_fg
                        .map_or_else(|| heading_style(lvl), |fg| Style::fg(fg).bold());
                    style_stack.push(style);
                }
                Tag::BlockQuote(_) => {
                    if !inline_buf.is_empty() {
                        flush_inline(
                            &mut inline_buf,
                            blockquote_depth,
                            &mut item_stack,
                            &callout_ctx,
                            out,
                        );
                    }
                    blockquote_depth += 1;
                    let base = callout_ctx
                        .on_bq_start(text, &range, width, out)
                        .unwrap_or_else(|| Style::default().dim().italic());
                    style_stack.push(base);
                }
                Tag::List(start_num) => {
                    if !inline_buf.is_empty() {
                        flush_inline(
                            &mut inline_buf,
                            blockquote_depth,
                            &mut item_stack,
                            &callout_ctx,
                            out,
                        );
                    }
                    list_stack.push(ListState {
                        ordered_next: start_num,
                    });
                }
                Tag::Item => {
                    let stack_level = list_stack.len().saturating_sub(1);
                    let src_level = leading_spaces_at(text, range.start) / 2;
                    let level = base_list_level + stack_level.max(src_level);
                    let ordered_number = list_stack.last_mut().and_then(|ls| {
                        let n = ls.ordered_next?;
                        ls.ordered_next = Some(n + 1);
                        Some(n)
                    });
                    item_stack.push(PendingListItem {
                        level,
                        ordered_number,
                        task: None,
                        emitted: false,
                    });
                }
                Tag::CodeBlock(kind) => {
                    if !inline_buf.is_empty() {
                        flush_inline(
                            &mut inline_buf,
                            blockquote_depth,
                            &mut item_stack,
                            &callout_ctx,
                            out,
                        );
                    }
                    let (lang, title, is_fenced) = match kind {
                        CodeBlockKind::Fenced(info) => (
                            info.split_whitespace().next().unwrap_or("").to_owned(),
                            parse_fence_title(&info),
                            true,
                        ),
                        CodeBlockKind::Indented => (String::new(), None, false),
                    };
                    in_code_block = Some((lang, title, String::new(), is_fenced));
                }
                Tag::Table(aligns) => {
                    if !inline_buf.is_empty() {
                        flush_inline(
                            &mut inline_buf,
                            blockquote_depth,
                            &mut item_stack,
                            &callout_ctx,
                            out,
                        );
                    }
                    table = Some(TableBuilder {
                        aligns,
                        in_head: false,
                        header: Vec::new(),
                        rows: Vec::new(),
                        current_row: Vec::new(),
                        current_cell: Vec::new(),
                    });
                }
                Tag::TableHead => {
                    if let Some(tb) = table.as_mut() {
                        tb.in_head = true;
                        tb.current_row.clear();
                    }
                    let cur = *style_stack.last().unwrap_or(&Style::default());
                    style_stack.push(cur.bold());
                }
                Tag::TableRow => {
                    if let Some(tb) = table.as_mut() {
                        tb.current_row.clear();
                    }
                }
                Tag::TableCell => {
                    if let Some(tb) = table.as_mut() {
                        tb.current_cell.clear();
                    }
                }
                Tag::Strong => {
                    let cur = *style_stack.last().unwrap_or(&Style::default());
                    style_stack.push(cur.bold());
                }
                Tag::Emphasis => {
                    let cur = *style_stack.last().unwrap_or(&Style::default());
                    style_stack.push(cur.italic());
                }
                Tag::Strikethrough => {
                    let cur = *style_stack.last().unwrap_or(&Style::default());
                    style_stack.push(Style {
                        fg: Color::Grey,
                        strikethrough: true,
                        ..cur
                    });
                }
                Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. } => {
                    let cur = *style_stack.last().unwrap_or(&Style::default());
                    let fg = if heading_depth > 0 {
                        cur.fg
                    } else {
                        inline_code.link_fg.unwrap_or(cur.fg)
                    };
                    style_stack.push(Style {
                        fg,
                        underline: true,
                        ..cur
                    });
                    let buf = active_span_buf(&mut inline_buf, &mut table);
                    link_stack.push(LinkFrame {
                        dest_url: dest_url.into_string(),
                        label_start: buf.len(),
                    });
                }
                Tag::HtmlBlock => {
                    flush_inline(
                        &mut inline_buf,
                        blockquote_depth,
                        &mut item_stack,
                        &callout_ctx,
                        out,
                    );
                }
                _ => {}
            },
            Event::End(tag_end) => match tag_end {
                TagEnd::Paragraph => {
                    flush_inline(
                        &mut inline_buf,
                        blockquote_depth,
                        &mut item_stack,
                        &callout_ctx,
                        out,
                    );
                }
                TagEnd::Heading(_) => {
                    heading_depth = heading_depth.saturating_sub(1);
                    flush_inline(
                        &mut inline_buf,
                        blockquote_depth,
                        &mut item_stack,
                        &callout_ctx,
                        out,
                    );
                    if style_stack.len() > 1 {
                        style_stack.pop();
                    }
                }
                TagEnd::BlockQuote(_) => {
                    flush_inline(
                        &mut inline_buf,
                        blockquote_depth,
                        &mut item_stack,
                        &callout_ctx,
                        out,
                    );
                    callout_ctx.on_bq_end();
                    blockquote_depth = blockquote_depth.saturating_sub(1);
                    if style_stack.len() > 1 {
                        style_stack.pop();
                    }
                }
                TagEnd::List(_) => {
                    list_stack.pop();
                }
                TagEnd::Item => {
                    if !inline_buf.is_empty() {
                        flush_inline(
                            &mut inline_buf,
                            blockquote_depth,
                            &mut item_stack,
                            &callout_ctx,
                            out,
                        );
                    } else if let Some(item) = item_stack.last_mut()
                        && !item.emitted
                    {
                        let (first, cont) = item.prefixes(blockquote_depth, marker_fg);
                        item.emitted = true;
                        out.extend(wrap_spans(&[], &first, &cont, width));
                    }
                    item_stack.pop();
                }
                TagEnd::CodeBlock => {
                    if let Some((lang, title, code, is_fenced)) = in_code_block.take() {
                        let source = &text[range.start..range.end];
                        let closed = if is_fenced {
                            fenced_block_closed(source, blockquote_depth)
                        } else {
                            true
                        };
                        let mut lines: Vec<Cow<'_, str>> = if code.is_empty() {
                            Vec::new()
                        } else {
                            let trimmed = code.strip_suffix('\n').unwrap_or(&code);
                            trimmed
                                .split('\n')
                                .map(|l| Cow::Borrowed(l.strip_suffix('\r').unwrap_or(l)))
                                .collect()
                        };
                        // Preserve an incomplete whitespace-only trailing line inside a streaming
                        // unclosed fence so `OpenFenceCache` matches `render` byte-for-byte.
                        if is_fenced
                            && !closed
                            && let Some(last_nl) = source.rfind('\n')
                        {
                            let raw_tail = &source[last_nl + 1..];
                            let partial_raw = strip_blockquote_prefixes(raw_tail, blockquote_depth)
                                .unwrap_or(raw_tail);
                            if !partial_raw.is_empty()
                                && partial_raw
                                    .bytes()
                                    .all(|b| b == b' ' || b == b'\t' || b == b'\r')
                                && (code.is_empty() || code.ends_with('\n'))
                            {
                                let line_start =
                                    text[..range.start].rfind('\n').map_or(0, |p| p + 1);
                                let line_end = text[line_start..]
                                    .find('\n')
                                    .map_or(text.len(), |p| line_start + p);
                                let first_line = text[line_start..line_end]
                                    .strip_suffix('\r')
                                    .unwrap_or(&text[line_start..line_end]);
                                let first_inner =
                                    strip_blockquote_prefixes(first_line, blockquote_depth)
                                        .unwrap_or(first_line);
                                let fence_indent = parse_fence_open(first_inner)
                                    .map_or(0, |(indent, _, _, _)| indent);
                                let partial = partial_raw.strip_suffix('\r').unwrap_or(partial_raw);
                                lines.push(strip_fence_indent(partial, fence_indent));
                            }
                        }
                        render_code_block_with_title(
                            &lines,
                            &lang,
                            title.as_deref(),
                            closed,
                            blockquote_depth,
                            width,
                            out,
                        );
                    }
                }
                TagEnd::Table => {
                    if let Some(tb) = table.take() {
                        render_table_parsed(&tb.header, &tb.aligns, &tb.rows, width, out);
                    }
                }
                TagEnd::TableHead => {
                    if let Some(tb) = table.as_mut() {
                        tb.header = std::mem::take(&mut tb.current_row);
                        tb.in_head = false;
                    }
                    if style_stack.len() > 1 {
                        style_stack.pop();
                    }
                }
                TagEnd::TableRow => {
                    if let Some(tb) = table.as_mut() {
                        let row = std::mem::take(&mut tb.current_row);
                        tb.rows.push(row);
                    }
                }
                TagEnd::TableCell => {
                    if let Some(tb) = table.as_mut() {
                        let cell = std::mem::take(&mut tb.current_cell);
                        tb.current_row.push(cell);
                    }
                }
                TagEnd::Strong | TagEnd::Emphasis | TagEnd::Strikethrough => {
                    if style_stack.len() > 1 {
                        style_stack.pop();
                    }
                }
                TagEnd::Link | TagEnd::Image => {
                    if style_stack.len() > 1 {
                        style_stack.pop();
                    }
                    if let Some(link) = link_stack.pop() {
                        let buf = active_span_buf(&mut inline_buf, &mut table);
                        let label: String = buf[link.label_start.min(buf.len())..]
                            .iter()
                            .map(|s| s.text.as_ref())
                            .collect();
                        let label_trimmed = label.trim().to_owned();
                        let sanitized_url = sanitize_osc_text(&link.dest_url);
                        let trimmed_url = sanitized_url.trim();
                        let replaced_pr = maybe_replace_pr_link(
                            buf,
                            link.label_start,
                            &label_trimmed,
                            trimmed_url,
                            matches!(tag_end, TagEnd::Link),
                            inline_code.badge_theme,
                        );
                        if matches!(tag_end, TagEnd::Link) && !replaced_pr {
                            file_icons::insert_link_path_icon(
                                buf,
                                link.label_start,
                                trimmed_url,
                                &label_trimmed,
                                inline_code.badge_theme,
                                (heading_depth > 0)
                                    .then(|| style_stack.last().map_or(Color::Grey, |s| s.fg)),
                            );
                        }
                        if !trimmed_url.is_empty()
                            && trimmed_url != label_trimmed
                            && !is_unsafe_url_scheme(trimmed_url)
                        {
                            let url_fg = if heading_depth > 0 {
                                style_stack.last().map_or(Color::Grey, |s| s.fg)
                            } else {
                                Color::Grey
                            };
                            push_span(buf, &format!(" ({trimmed_url})"), Style::fg(url_fg));
                        }
                    }
                }
                TagEnd::HtmlBlock => {
                    flush_inline(
                        &mut inline_buf,
                        blockquote_depth,
                        &mut item_stack,
                        &callout_ctx,
                        out,
                    );
                }
                _ => {}
            },
            Event::TaskListMarker(checked) => {
                if let Some(item) = item_stack.last_mut() {
                    item.task = Some(checked);
                }
            }
            Event::Rule => {
                if !inline_buf.is_empty() {
                    flush_inline(
                        &mut inline_buf,
                        blockquote_depth,
                        &mut item_stack,
                        &callout_ctx,
                        out,
                    );
                }
                out.push(Line::owned_styled(
                    "─".repeat(width),
                    Style::fg(Color::Grey),
                ));
            }
            Event::Text(t) => {
                if let Some((_, _, ref mut code, _)) = in_code_block {
                    code.push_str(&t);
                } else if heading_depth == 0
                    && link_stack.is_empty()
                    && inline_code.badge_theme.is_some()
                    && inline_code.link_fg.is_some()
                {
                    pending_text.push_str(&t);
                } else {
                    let cur = *style_stack.last().unwrap_or(&Style::default());
                    push_span(active_span_buf(&mut inline_buf, &mut table), &t, cur);
                }
            }
            Event::Code(code) => {
                let buf = active_span_buf(&mut inline_buf, &mut table);
                if maybe_push_code_badge(
                    buf,
                    &code,
                    !link_stack.is_empty(),
                    heading_depth > 0,
                    inline_code.badge_theme,
                ) {
                    continue;
                }
                let cur = *style_stack.last().unwrap_or(&Style::default());
                let is_ref = !link_stack.is_empty() || is_path_or_url(&code);
                if link_stack.is_empty() && is_ref {
                    file_icons::push_path_icon(
                        buf,
                        &code,
                        inline_code.badge_theme,
                        (heading_depth > 0).then_some(cur.fg),
                        cur,
                    );
                }
                let fg = if heading_depth > 0 {
                    cur.fg
                } else if is_ref {
                    inline_code.link_fg.unwrap_or(Color::Cyan)
                } else {
                    inline_code.palette_fg.unwrap_or(Color::Cyan)
                };
                let mut code_style = Style { fg, ..cur };
                if is_ref {
                    code_style.underline = true;
                } else if inline_code.bg != Color::Default {
                    code_style.bg = inline_code.bg;
                }
                push_span(buf, &code, code_style);
            }
            Event::Html(html) => {
                if let Some((_, _, ref mut code, _)) = in_code_block {
                    code.push_str(&html);
                } else {
                    let cur = *style_stack.last().unwrap_or(&Style::default());
                    if table.is_some() {
                        let buf = active_span_buf(&mut inline_buf, &mut table);
                        push_span(buf, html.trim_end_matches(['\r', '\n']), cur);
                    } else {
                        for part in html.split_inclusive('\n') {
                            let has_nl = part.ends_with('\n');
                            let clean = part.trim_end_matches(['\r', '\n']);
                            if !clean.is_empty() {
                                push_span(&mut inline_buf, clean, cur);
                            }
                            if has_nl {
                                flush_inline(
                                    &mut inline_buf,
                                    blockquote_depth,
                                    &mut item_stack,
                                    &callout_ctx,
                                    out,
                                );
                            }
                        }
                    }
                }
            }
            Event::InlineHtml(html) => {
                if let Some((_, _, ref mut code, _)) = in_code_block {
                    code.push_str(&html);
                } else {
                    let cur = *style_stack.last().unwrap_or(&Style::default());
                    let buf = active_span_buf(&mut inline_buf, &mut table);
                    push_span(buf, html.trim_end_matches(['\r', '\n']), cur);
                }
            }
            Event::SoftBreak => {
                let cur = *style_stack.last().unwrap_or(&Style::default());
                let buf = active_span_buf(&mut inline_buf, &mut table);
                push_span(buf, " ", cur);
            }
            Event::HardBreak => {
                if table.is_some() {
                    let cur = *style_stack.last().unwrap_or(&Style::default());
                    let buf = active_span_buf(&mut inline_buf, &mut table);
                    push_span(buf, " ", cur);
                } else {
                    flush_inline(
                        &mut inline_buf,
                        blockquote_depth,
                        &mut item_stack,
                        &callout_ctx,
                        out,
                    );
                }
            }
            _ => {}
        }
    }
    if !pending_text.is_empty() {
        flush_prose(
            &mut pending_text,
            active_span_buf(&mut inline_buf, &mut table),
            *style_stack.last().unwrap_or(&Style::default()),
            inline_code.link_fg,
            inline_code.badge_theme,
        );
    }
    if !inline_buf.is_empty() {
        flush_inline(
            &mut inline_buf,
            blockquote_depth,
            &mut item_stack,
            &callout_ctx,
            out,
        );
    }
}

pub(super) fn active_span_buf<'a>(
    inline_buf: &'a mut Vec<Span>,
    table: &'a mut Option<TableBuilder>,
) -> &'a mut Vec<Span> {
    if let Some(tb) = table.as_mut() {
        &mut tb.current_cell
    } else {
        inline_buf
    }
}

pub(super) fn is_blank_line(line: Option<&Line>) -> bool {
    line.is_some_and(|l| l.0.is_empty() || l.0.iter().all(|s| s.text.is_empty()))
}

/// Strip C0 (`< 0x20`), DEL (`0x7F`), C1 (`0x80..=0x9F`), `ESC`, `BEL`, `ST` (`\x1b\\` and
/// `\u{009C}`), and embedded escape sequences from a URL or label before rendering or `OSC 8`
/// hyperlink interpolation (`CVE-2026-47090`).
pub(crate) fn sanitize_osc_text(input: &str) -> String {
    sanitize_terminal_text(input).into_owned()
}

#[cfg(test)]
mod osc8_tests {
    use super::*;

    /// An OSC 8 hyperlink as a host would write it, or `None` for an unsafe address.
    fn format_osc8_link(url: &str, label: &str) -> Option<String> {
        let url = sanitize_osc_text(url);
        let url = url.trim();
        if url.is_empty() || is_unsafe_url_scheme(url) {
            return None;
        }
        let label = sanitize_osc_text(label);
        Some(format!("\x1b]8;;{url}\x1b\\{label}\x1b]8;;\x1b\\"))
    }

    #[test]
    fn sanitize_osc_text_and_format_osc8_link_block_st_bel_and_c1_breakouts() {
        let st_breakout = "https://example.com/\x1b\\evil\x1b]52;c;cHduZWQ=\x07";
        let bel_breakout = "https://example.com/\x07\x1b[31mred\x7f\u{009c}\u{009d}0;title\x07";

        let clean_st = sanitize_osc_text(st_breakout);
        assert_eq!(clean_st, "https://example.com/evil");
        let clean_bel = sanitize_osc_text(bel_breakout);
        assert_eq!(clean_bel, "https://example.com/red");

        let osc8 = format_osc8_link(st_breakout, "click\x1b\\\x07\u{009c}here").expect("osc8");
        assert_eq!(
            osc8,
            "\x1b]8;;https://example.com/evil\x1b\\clickhere\x1b]8;;\x1b\\"
        );
        assert_eq!(osc8.matches("\x1b]8;;").count(), 2);
        assert!(!osc8.contains('\x07'));
        assert!(!osc8.contains("52;c;"));

        // Control-prefixed unsafe schemes cannot bypass is_unsafe_url_scheme.
        assert!(format_osc8_link("\x07javascript:alert(1)", "x").is_none());
        assert!(format_osc8_link("\x1b[31mdata:text/html,hi", "x").is_none());
    }

    #[test]
    fn markdown_link_rendering_strips_osc_breakout_and_blocks_control_prefixed_js_scheme() {
        let mut lines = Vec::new();
        let md = concat!(
            "[ok](<https://example.com/\x1b\\foo\x07\u{009c}>) ",
            "[bad](<\x07javascript:alert(1)>)"
        );
        render_raw(md, 120, &mut lines);
        let rendered: String = lines
            .iter()
            .flat_map(|l| l.0.iter().map(|s| s.text.as_ref()))
            .collect();
        assert!(
            rendered.contains("ok (https://example.com/foo)"),
            "{rendered:?}"
        );
        assert!(!rendered.contains("javascript:"), "{rendered:?}");
        assert!(
            !rendered.contains('\x1b') && !rendered.contains('\x07'),
            "{rendered:?}"
        );
    }
}
