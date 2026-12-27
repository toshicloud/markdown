//! CommonMark section 4.7 link reference definitions: a stateless candidate probe, and
//! [`DocumentLinks`], which draws a document that has definitions block by block.
//!
//! Every CommonMark link reference definition (single-line, multi-line, nested in lists or
//! blockquotes, or following fences/HTML comments) must contain the literal 2-byte ASCII sequence
//! `]:`. Using a pure stateless byte scan as the pre-filter while `pulldown-cmark`'s
//! `Parser::reference_definitions()` remains authoritative makes false negatives mathematically
//! impossible across arbitrary nesting and chunk splits.

use std::collections::HashSet;
use std::ops::Range;

use pulldown_cmark::{CodeBlockKind, Event, Parser, Tag, TagEnd};

use super::block::{InlineCodeStyle, is_blank_line, render_cmark_block};
use super::markdown_options;
use super::parse::fenced_block_closed;
use crate::types::Line;
use crate::types::Palette;

/// True iff `bytes` contains the literal 2-byte ASCII sequence `]:` required by every CommonMark
/// link reference definition.
pub(super) fn bytes_have_candidate(bytes: &[u8]) -> bool {
    bytes.windows(2).any(|w| w == b"]:")
}

/// Fast stateless pre-filter: true iff `text` contains `]:`.
pub(super) fn has_candidate(text: &str) -> bool {
    bytes_have_candidate(text.as_bytes())
}

/// Authoritative CommonMark/GFM check via `pulldown-cmark`.
pub(super) fn has_reference_definitions(text: &str) -> bool {
    Parser::new_ext(text, markdown_options())
        .reference_definitions()
        .iter()
        .next()
        .is_some()
}

/// True iff `text` has a parser-proven top-level fenced code block opening at `fence_start`,
/// outside any list, blockquote, or HTML container. Only such a fence is a literal span whose
/// body cannot hold a CommonMark section 4.7 link reference definition.
pub(super) fn is_top_level_open_fence(text: &str, fence_start: usize) -> bool {
    let marker_start = fence_start
        + text
            .as_bytes()
            .get(fence_start..)
            .map_or(0, |bytes| bytes.iter().take_while(|&&b| b == b' ').count());
    let mut containers = 0usize;
    for (event, range) in Parser::new_ext(text, markdown_options()).into_offset_iter() {
        match event {
            Event::Start(Tag::List(_))
            | Event::Start(Tag::Item)
            | Event::Start(Tag::BlockQuote(_)) => {
                containers += 1;
            }
            Event::End(TagEnd::List(_))
            | Event::End(TagEnd::Item)
            | Event::End(TagEnd::BlockQuote(_)) => {
                containers = containers.saturating_sub(1);
            }
            Event::Start(Tag::CodeBlock(_)) if containers == 0 && range.start == marker_start => {
                return true;
            }
            _ => {}
        }
    }
    false
}

// ---------------------------------------------------------------------------
// Block-by-block rendering of a document with definitions
// ---------------------------------------------------------------------------

/// How every block of one render is drawn.
#[derive(Clone, Copy)]
pub(super) struct Paint<'p> {
    pub(super) width: usize,
    pub(super) inline_code: InlineCodeStyle,
    pub(super) palette: Option<&'p Palette>,
}

impl Paint<'_> {
    /// Fit the colors of `lines`, from the one at `start` on, to the palette.
    pub(super) fn adapt_from(&self, lines: &mut [Line], start: usize) {
        if let Some(palette) = self.palette {
            palette.adapt_lines_colors(&mut lines[start..]);
        }
    }
}

/// A finished block whose rendered lines the streaming cache keeps.
#[derive(Clone, Debug)]
pub(super) struct CommittedBlock {
    /// The source lines it covers.
    pub(super) bytes: Range<usize>,
    /// Its rendered lines, without the blank line that separates it from the block above.
    pub(super) lines: Range<usize>,
    /// Whether it holds a `[`, without which no definition can change it.
    pub(super) has_bracket: bool,
    /// Whether a blank line separates it from the block above.
    pub(super) gap: bool,
    /// Whether it was drawn outside any list, so the same source drawn as a top-level block of a
    /// document with definitions has the same lines.
    pub(super) plain: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BlockKind {
    Paragraph,
    /// A heading or a rule: finished with its line.
    Line,
    Fence,
    Table,
    Quote,
    /// A list, an HTML block or indented code, which a blank line does not end.
    Other,
}

/// A top-level block, as the parser reads a piece of the document that starts between two blocks.
struct TopBlock {
    /// The lines it covers, relative to the piece.
    bytes: Range<usize>,
    kind: BlockKind,
    gap: bool,
    below: Below,
}

/// What a block leaves for the gap below it, once it is committed and no longer parsed.
#[derive(Clone, Copy, Debug)]
struct Below {
    /// Whether what its last line holds after the block already reads as a blank line.
    blank: bool,
    /// Whether it is a list. The parser stretches one over the definitions below it, into the line of
    /// the next block, so the indentation there does not read as a blank line below a definition.
    list: bool,
}

/// A link reference definition: `[label]: url`. Titles are not drawn, so they are not kept.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct RefDef {
    label: String,
    url: String,
}

fn has_blank_line(text: &str) -> bool {
    text.lines().any(|line| line.trim().is_empty())
}

/// The start of the line that holds `at`.
fn line_start(piece: &str, at: usize) -> usize {
    piece[..at].rfind(['\n', '\r']).map_or(0, |nl| nl + 1)
}

/// The offset after the line ending of the line that `end` stands on or right after.
fn line_end(piece: &str, end: usize) -> usize {
    let bytes = piece.as_bytes();
    let newline = if end > 0 && matches!(bytes[end - 1], b'\n' | b'\r') {
        end - 1
    } else {
        match bytes[end..].iter().position(|b| matches!(b, b'\n' | b'\r')) {
            Some(n) => end + n,
            None => return bytes.len(),
        }
    };
    let crlf = bytes[newline] == b'\r' && bytes.get(newline + 1) == Some(&b'\n');
    newline + 1 + usize::from(crlf)
}

/// The top-level blocks of `piece`, and its definitions with where each starts. `gap_above` is the
/// `below` of the block before the piece; `None` when the piece starts the document.
fn scan(piece: &str, gap_above: Option<Below>) -> (Vec<TopBlock>, Vec<(usize, RefDef)>) {
    let parser = Parser::new_ext(piece, markdown_options());
    let mut defs: Vec<(usize, RefDef)> = parser
        .reference_definitions()
        .iter()
        .map(|(label, def)| {
            let (label, url) = (label.to_owned(), def.dest.to_string());
            (def.span.start, RefDef { label, url })
        })
        .collect();
    defs.sort_by_key(|(start, _)| *start);

    let mut blocks: Vec<TopBlock> = Vec::new();
    let mut depth = 0usize;
    let mut above = gap_above.map(|below| (0, below));
    for (event, range) in parser.into_offset_iter() {
        let kind = match &event {
            Event::End(tag) => {
                depth -= 1;
                // A stretched list still ends with its last item, but for the blank lines below an
                // empty one.
                if let Some(list) = blocks.last_mut() {
                    match tag {
                        TagEnd::Item if depth == 1 => list.bytes.end = line_end(piece, range.end),
                        TagEnd::List(_) if depth == 0 => {
                            list.below = Below {
                                blank: false,
                                list: true,
                            };
                            let rest = &piece[list.bytes.end..range.end.max(list.bytes.end)];
                            list.bytes.end += rest
                                .split_inclusive('\n')
                                .take_while(|line| line.trim().is_empty())
                                .map(str::len)
                                .sum::<usize>();
                        }
                        _ => {}
                    }
                }
                continue;
            }
            Event::Start(tag) => {
                depth += 1;
                if depth > 1 {
                    continue;
                }
                match tag {
                    Tag::Paragraph => BlockKind::Paragraph,
                    Tag::Heading { .. } => BlockKind::Line,
                    Tag::CodeBlock(CodeBlockKind::Fenced(_)) => BlockKind::Fence,
                    Tag::Table(_) => BlockKind::Table,
                    Tag::BlockQuote(_) => BlockKind::Quote,
                    _ => BlockKind::Other,
                }
            }
            _ if depth > 0 => continue,
            Event::Rule => BlockKind::Line,
            _ => BlockKind::Other,
        };
        let mut start = line_start(piece, range.start);
        let gap = above.is_some_and(|(end, below)| {
            let defined = piece
                .get(end..start)
                .is_some_and(|text| !text.trim().is_empty());
            let to = if below.list && defined {
                start
            } else {
                range.start
            };
            below.blank || piece.get(end..to).is_some_and(has_blank_line)
        });
        if matches!(kind, BlockKind::Paragraph | BlockKind::Line) {
            // Right under a definition, a lone `-` or an indented line is a paragraph; without the
            // definition it is a list or code. So the block takes in the definitions it touches.
            let floor = blocks.last().map_or(0, |last: &TopBlock| last.bytes.end);
            while start > floor {
                let line = line_start(piece, start - 1);
                if piece[line..start].trim().is_empty() {
                    break;
                }
                start = line.max(floor);
            }
        }
        let end = line_end(piece, range.end);
        blocks.push(TopBlock {
            bytes: start..end,
            kind,
            gap,
            below: Below {
                blank: has_blank_line(&piece[range.end..end]),
                list: false,
            },
        });
        above = Some((
            range.end,
            Below {
                blank: false,
                list: false,
            },
        ));
    }
    (blocks, defs)
}

/// Whether nothing appended after `piece`, which ends with a line ending, can change its last block.
fn is_finished(block: &TopBlock, piece: &str) -> bool {
    match block.kind {
        BlockKind::Line => true,
        BlockKind::Fence => fenced_block_closed(&piece[block.bytes.clone()], 0),
        BlockKind::Paragraph | BlockKind::Table | BlockKind::Quote => piece[block.bytes.end..]
            .split_inclusive('\n')
            .next()
            .is_some_and(|line| line.trim().is_empty()),
        BlockKind::Other => false,
    }
}

/// Whether `text` may refer to `label`. The parser folds case and joins lines before it compares
/// labels, so any label or text this cannot compare byte by byte counts as referring to it.
fn may_refer(text: &str, label: &str) -> bool {
    let plain = label
        .bytes()
        .all(|b| b.is_ascii_graphic() && !matches!(b, b'\\' | b'|'));
    !plain
        || text
            .as_bytes()
            .windows(label.len().max(1))
            .any(|part| part.eq_ignore_ascii_case(label.as_bytes()))
        // The letters outside ASCII that fold to ASCII ones.
        || text
            .chars()
            .any(|c| matches!(c, 'ß' | 'ẞ' | 'ſ' | '\u{212a}' | '\u{fb00}'..='\u{fb06}'))
}

fn push_gap(gap: bool, out: &mut Vec<Line>) {
    if gap && !out.is_empty() && !is_blank_line(out.last()) {
        out.push(Line::default());
    }
}

/// The definitions of a document that has some, and what its next block needs to know of the ones
/// above. [`super::render`] parses such a document whole; this draws the same lines one top-level
/// block at a time, each with the definitions it may refer to, so a definition that arrives late
/// redraws only the blocks that use it.
#[derive(Clone, Debug, Default)]
pub(super) struct DocumentLinks {
    /// Definitions among the committed blocks, which are final.
    committed: Vec<RefDef>,
    /// The labels of `committed`.
    committed_labels: HashSet<String>,
    /// Definitions after them, which the next token may still change.
    tail: Vec<RefDef>,
    gap_above: Option<Below>,
    /// Blocks drawn before the document had a definition, and the lines they index.
    earlier: (Vec<CommittedBlock>, Vec<Line>),
    /// How many times a committed block was drawn.
    #[cfg(test)]
    pub(super) committed_draws: usize,
}

impl DocumentLinks {
    /// Start from what was drawn while the document had no definition.
    pub(super) fn new(blocks: Vec<CommittedBlock>, lines: Vec<Line>) -> Self {
        Self {
            earlier: (blocks, lines),
            ..Self::default()
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.committed.is_empty() && self.tail.is_empty()
    }

    /// Read `text` from `from`, the end of the last of `blocks`: take in its definitions, redraw the
    /// committed blocks they change, and commit the blocks finished before `limit`. `lines` holds
    /// the lines of `blocks` alone. Returns the end of the last committed block, and the first of `lines`
    /// that was redrawn, moved or added.
    pub(super) fn advance(
        &mut self,
        text: &str,
        from: usize,
        limit: usize,
        paint: Paint<'_>,
        blocks: &mut Vec<CommittedBlock>,
        lines: &mut Vec<Line>,
    ) -> (usize, usize) {
        // Only whole lines are final.
        let whole = text[from..limit]
            .rfind('\n')
            .map_or(from, |nl| from + nl + 1);
        let piece = &text[from..whole];
        let (mut finished, _) = scan(piece, self.gap_above);
        if finished
            .last()
            .is_some_and(|last| !is_finished(last, piece))
        {
            finished.pop();
        }
        let end = finished.last().map_or(0, |last| last.bytes.end);

        let (_, found) = scan(&text[from..], self.gap_above);
        let changed = self.take_definitions(found, end);
        let dirty_from = self.redraw(text, &changed, paint, blocks, lines);

        let (earlier, mut earlier_lines) = std::mem::take(&mut self.earlier);
        for block in &finished {
            push_gap(block.gap, lines);
            let bytes = from + block.bytes.start..from + block.bytes.end;
            let source = &text[bytes.clone()];
            let start = lines.len();
            if let Some(same) = drawn_earlier(&earlier, text, &bytes, block.kind) {
                lines.extend(
                    earlier_lines[same.lines.clone()]
                        .iter_mut()
                        .map(std::mem::take),
                );
                // The line renderer adds a heading's separator itself.
                while lines.len() > start && is_blank_line(lines.last()) {
                    lines.pop();
                }
            } else {
                self.draw_committed(source, paint, lines);
            }
            blocks.push(CommittedBlock {
                has_bracket: source.contains('['),
                bytes,
                lines: start..lines.len(),
                gap: block.gap,
                plain: false,
            });
        }
        if let Some(last) = finished.last() {
            self.gap_above = Some(last.below);
        }
        (from + end, dirty_from)
    }

    /// Replace the tail's definitions with `found`, those before `end` now being final. Returns the
    /// labels that resolve differently.
    fn take_definitions(&mut self, found: Vec<(usize, RefDef)>, end: usize) -> Vec<String> {
        let known = |def: &RefDef| self.committed_labels.contains(&def.label);
        let before: HashSet<&RefDef> = self.tail.iter().collect();
        let now: HashSet<&RefDef> = found.iter().map(|(_, def)| def).collect();
        let changed = before
            .symmetric_difference(&now)
            .filter(|def| !known(def))
            .map(|def| def.label.clone())
            .collect();
        let (last, tail): (Vec<_>, Vec<_>) = found
            .into_iter()
            .filter(|(_, def)| !known(def))
            .partition(|(start, _)| *start < end);
        for (_, def) in last {
            self.committed_labels.insert(def.label.clone());
            self.committed.push(def);
        }
        self.tail = tail.into_iter().map(|(_, def)| def).collect();
        changed
    }

    /// Draw the committed blocks that may refer to a `changed` label again, moving the lines of the
    /// others as they are. Returns the first line that may differ: the end of `lines` when none does.
    fn redraw(
        &mut self,
        text: &str,
        changed: &[String],
        paint: Paint<'_>,
        blocks: &mut [CommittedBlock],
        lines: &mut Vec<Line>,
    ) -> usize {
        let is_stale = |block: &CommittedBlock| {
            block.has_bracket
                && changed
                    .iter()
                    .any(|label| may_refer(&text[block.bytes.clone()], label))
        };
        let Some(first) = blocks.iter().position(is_stale) else {
            return lines.len();
        };
        let mut old = std::mem::take(lines);
        let kept = first
            .checked_sub(1)
            .map_or(0, |above| blocks[above].lines.end);
        lines.extend(old[..kept].iter_mut().map(std::mem::take));
        for block in &mut blocks[first..] {
            push_gap(block.gap, lines);
            let start = lines.len();
            if is_stale(block) {
                self.draw_committed(&text[block.bytes.clone()], paint, lines);
            } else {
                lines.extend(old[block.lines.clone()].iter_mut().map(std::mem::take));
            }
            block.lines = start..lines.len();
        }
        kept
    }

    fn draw_committed(&mut self, source: &str, paint: Paint<'_>, out: &mut Vec<Line>) {
        #[cfg(test)]
        {
            self.committed_draws += 1;
        }
        self.draw(source, paint, out);
    }

    /// Draw one top-level block with the definitions it may refer to written above it.
    fn draw(&self, source: &str, paint: Paint<'_>, out: &mut Vec<Line>) {
        let mut with_defs = String::new();
        if source.contains('[') {
            for def in self.committed.iter().chain(&self.tail) {
                if may_refer(source, &def.label) {
                    def.write(&mut with_defs);
                }
            }
        }
        let start = out.len();
        if with_defs.is_empty() {
            render_cmark_block(source, 0, 0, paint.width, paint.inline_code, out);
        } else {
            with_defs.push('\n');
            with_defs.push_str(source);
            render_cmark_block(&with_defs, 0, 0, paint.width, paint.inline_code, out);
        }
        paint.adapt_from(out, start);
    }

    /// Draw `tail`, what follows the committed blocks.
    pub(super) fn draw_tail(&self, tail: &str, paint: Paint<'_>, out: &mut Vec<Line>) {
        for block in scan(tail, self.gap_above).0 {
            push_gap(block.gap, out);
            self.draw(&tail[block.bytes], paint, out);
        }
    }

    /// When `tail` ends in a top-level fence, draw what stands above the fence and return where it
    /// starts, for the caller to draw it line by line.
    pub(super) fn draw_above_fence(
        &self,
        tail: &str,
        paint: Paint<'_>,
        out: &mut Vec<Line>,
    ) -> Option<usize> {
        let (blocks, _) = scan(tail, self.gap_above);
        let (fence, above) = blocks.split_last()?;
        if fence.kind != BlockKind::Fence || is_finished(fence, tail) {
            return None;
        }
        for block in above {
            push_gap(block.gap, out);
            self.draw(&tail[block.bytes.clone()], paint, out);
        }
        push_gap(fence.gap, out);
        Some(fence.bytes.start)
    }
}

impl RefDef {
    /// Write the definition as source that parses back to the same label and address.
    fn write(&self, out: &mut String) {
        out.push('[');
        out.push_str(&self.label);
        out.push_str("]: <");
        for c in self.url.chars() {
            match c {
                '<' | '>' | '\\' | '&' => out.extend(['\\', c]),
                '\n' => out.push_str("&#10;"),
                '\r' => out.push_str("&#13;"),
                _ => out.push(c),
            }
        }
        out.push_str(">\n");
    }
}

/// The block among `earlier` that was drawn from the source at `bytes` exactly as a top-level block
/// of `kind` is, and that no definition can change.
fn drawn_earlier<'b>(
    earlier: &'b [CommittedBlock],
    text: &str,
    bytes: &Range<usize>,
    kind: BlockKind,
) -> Option<&'b CommittedBlock> {
    if matches!(kind, BlockKind::Quote | BlockKind::Other) {
        return None;
    }
    let at = earlier
        .binary_search_by_key(&bytes.start, |block| block.bytes.start)
        .ok()?;
    let block = &earlier[at];
    let same = text[block.bytes.clone()].trim_end() == text[bytes.clone()].trim_end();
    (block.plain && !block.has_bracket && same).then_some(block)
}
