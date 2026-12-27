use pulldown_cmark::{CodeBlockKind, Event, Parser, Tag};

use super::block::{InlineCodeStyle, is_blank_line, render_raw_with_context};
use super::code::{
    HighlightState, Lang, detect_lang, highlight_code_line_stateful, is_tree_fence,
    render_code_footer, render_code_header_with_title, wrap_code_spans,
};
use super::heal::{HealMemory, heal_streaming_tail};
use super::markdown_options;
use super::parse::{
    is_fence_close, next_fence_line, parse_fence_open, parse_fence_title, strip_fence_indent,
};
use super::ref_def::{self, CommittedBlock, DocumentLinks, Paint};
use crate::types::Line;
use crate::types::Palette;

mod boundaries;
use boundaries::commit_boundaries;

// ---------------------------------------------------------------------------
// Incremental Streaming Markdown Cache
// ---------------------------------------------------------------------------

pub(super) const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
pub(super) const FNV_PRIME: u64 = 0x0100_0000_01b3;

pub(super) fn fnv1a_continue(mut hash: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash
}

pub(super) fn fnv1a_bytes(bytes: &[u8]) -> u64 {
    fnv1a_continue(FNV_OFFSET, bytes)
}

/// If `tail` contains a CommonMark fenced code block opener that is not closed by any later
/// line in `tail`, returns
/// `(fence_start, body_start, fence_indent, fence_ch, fence_len)` with offsets relative to `tail`.
pub(super) fn find_open_fence_in_tail(tail: &str) -> Option<(usize, usize, usize, char, usize)> {
    let mut pos = 0usize;
    let mut active: Option<(usize, usize, usize, char, usize)> = None;

    while let Some(fl) = next_fence_line(tail, pos) {
        if let Some((_, _, _, fch, flen)) = active {
            if is_fence_close(fl.line, fch, flen) {
                active = None;
            }
        } else if let Some(next) = fl.next
            && let Some((indent, fch, flen, _)) = parse_fence_open(fl.line)
        {
            active = Some((pos, next, indent, fch, flen));
        }
        let Some(next) = fl.next else { break };
        pos = next;
    }
    active
}

/// The language and title of the fence that `opener` opens, read through the parser as [`render`]
/// reads them, so escapes and entities resolve alike.
///
/// [`render`]: super::render
fn fence_info(opener: &str) -> (String, Option<String>) {
    match Parser::new_ext(opener, markdown_options()).next() {
        Some(Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(info)))) => (
            info.split_whitespace().next().unwrap_or("").to_owned(),
            parse_fence_title(&info),
        ),
        _ => (String::new(), None),
    }
}

#[derive(Clone, Debug)]
pub(super) struct OpenFenceCache {
    /// Absolute byte offset in `text` up to which `\n`-terminated code lines are cached.
    cached_end: usize,
    /// FNV-1a hash of `&text[committed_bytes..cached_end]`.
    cached_hash: u64,
    /// Number of lines in `all_lines` covering everything up to `cached_end`.
    cached_line_count: usize,
    fence_indent: usize,
    fence_ch: char,
    fence_len: usize,
    lang: Lang,
    /// What the highlighter is inside of at `cached_end`: a block comment, a raw string, or nothing.
    state: HighlightState,
}

impl OpenFenceCache {
    /// Absolute offset right after the first valid closing fence line at or after `cached_end`,
    /// when appended `text` closes the fence. Bytes after the returned offset are outside it.
    fn closing_fence_end(&self, text: &str) -> Option<usize> {
        let mut pos = self.cached_end;
        while let Some(fl) = next_fence_line(text, pos) {
            if is_fence_close(fl.line, self.fence_ch, self.fence_len) {
                // A trailing `\r` at EOF closes the fence; fall back to a full check rather than
                // committing past it, because the next chunk may form `\r\n` or start content.
                return Some(fl.next.unwrap_or(text.len()));
            }
            pos = fl.next?;
        }
        None
    }
}

/// Start of newly appended outside-fence bytes, backing up one byte only for a split `]\:`.
fn append_scan_start(text: &str, prev_len: usize) -> usize {
    if prev_len > 0 && text.as_bytes().get(prev_len - 1) == Some(&b']') {
        prev_len - 1
    } else {
        prev_len.min(text.len())
    }
}

/// Byte offset of the newline starting the notice a host puts where it cut the middle out of a long
/// document, if present. The text after it slides, so nothing past it is ever committed.
fn truncation_seam(text: &str) -> Option<usize> {
    let start = text.find("\n… [truncated ")?;
    text[start..]
        .contains(" bytes in TUI; full output saved in session] …\n")
        .then_some(start)
}

/// Incremental streaming markdown renderer that caches completed top-level blocks and already
/// highlighted lines of an open fenced code block, producing output identical to [`render`].
///
/// [`Self::render_append_streaming`] and [`Self::render_streaming`] also stabilize the uncommitted
/// tail while the reply streams; committed blocks are always verbatim.
///
/// [`render`]: super::render
#[derive(Clone, Debug)]
pub struct StreamingMarkdownCache {
    width: usize,
    committed_bytes: usize,
    committed_hash: u64,
    committed_line_count: usize,
    committed_list_hang: Option<usize>,
    /// The blocks of the committed prefix, in order.
    blocks: Vec<CommittedBlock>,
    pub(super) open_fence: Option<OpenFenceCache>,
    /// Raw rendered lines (including any trailing blank lines from committed blocks).
    all_lines: Vec<Line>,
    /// Length of `all_lines` excluding trailing blank lines, matching [`render`].
    ///
    /// [`render`]: super::render
    visible_len: usize,
    /// No line above this one has changed since the last call started.
    dirty_from: usize,
    last_len: usize,
    last_tail_hash: u64,
    /// The document's definitions, once it has one. Blocks are then the parser's top-level ones.
    pub(super) links: Option<DocumentLinks>,
    /// Monotone latch set once a `]:` candidate appears outside a parser-proven top-level fence.
    /// While set, appends that add outside-fence bytes run authoritative `pulldown-cmark` checks;
    /// fence-body-only deltas stay on the O(delta) fast path.
    seen_ref_def_marker: bool,
    palette: Option<Palette>,
    /// Whether the last render was of a reply still streaming.
    streaming: bool,
    heal_memory: HealMemory,
    /// The tail as written, while the lines show it healed.
    healed_tail: Option<String>,
}

impl Default for StreamingMarkdownCache {
    fn default() -> Self {
        Self::new()
    }
}

impl StreamingMarkdownCache {
    /// Create an empty cache.
    pub fn new() -> Self {
        Self {
            width: 0,
            committed_bytes: 0,
            committed_hash: FNV_OFFSET,
            committed_line_count: 0,
            committed_list_hang: None,
            blocks: Vec::new(),
            open_fence: None,
            all_lines: Vec::new(),
            visible_len: 0,
            dirty_from: 0,
            last_len: 0,
            last_tail_hash: FNV_OFFSET,
            links: None,
            seen_ref_def_marker: false,
            palette: None,
            streaming: false,
            heal_memory: HealMemory::default(),
            healed_tail: None,
        }
    }

    /// Configure the active theme palette for markdown styling (inline code pill colors and
    /// light-background ANSI adaptation); clears cached lines if the palette changes.
    pub fn set_palette(&mut self, palette: &Palette) {
        if self.palette.as_ref() != Some(palette) {
            self.palette = Some(palette.clone());
            self.clear();
        }
    }

    /// Clear all cached state while keeping the `Vec<Line>` allocation.
    pub fn clear(&mut self) {
        self.width = 0;
        self.uncommit();
        self.all_lines.clear();
        self.visible_len = 0;
        self.last_len = 0;
        self.links = None;
        self.seen_ref_def_marker = false;
        self.last_tail_hash = FNV_OFFSET;
        self.healed_tail = None;
    }

    /// Start the committed prefix over.
    fn uncommit(&mut self) {
        self.committed_bytes = 0;
        self.committed_hash = FNV_OFFSET;
        self.committed_line_count = 0;
        self.committed_list_hang = None;
        self.blocks.clear();
        self.open_fence = None;
        self.heal_memory = HealMemory::default();
        self.mark_dirty(0);
    }

    /// Byte offset of the committed prefix that will not be re-parsed on subsequent streaming appends.
    pub fn committed_bytes(&self) -> usize {
        self.committed_bytes
    }

    /// Number of rendered lines in the committed prefix.
    pub fn committed_line_count(&self) -> usize {
        self.committed_line_count
    }

    /// Whether an incremental open-fence body cache is active.
    #[cfg(test)]
    pub(super) fn open_fence_cached(&self) -> bool {
        self.open_fence.is_some()
    }

    /// Whether any outside-fence `]:` candidate latched authoritative reference checks.
    #[cfg(test)]
    pub(super) fn ref_def_marker_seen(&self) -> bool {
        self.seen_ref_def_marker
    }

    /// The most recently rendered lines.
    pub fn lines(&self) -> &[Line] {
        &self.all_lines[..self.visible_len]
    }

    /// Index of the first of [`Self::lines`] that the last `render*`, [`Self::set_palette`] or
    /// [`Self::clear`] call may have changed, or `lines().len()` when it changed none. No line above it
    /// changed, so a copy of the lines in another type is kept current by converting only the rest.
    ///
    /// While text is appended this is past the committed blocks. It is lower when an earlier line
    /// changes, as when a link reference definition arrives after the text that uses it.
    ///
    /// It covers one call: sync after each. Setting the palette already in use does not count as one.
    ///
    /// ```
    /// use toshi_markdown::StreamingMarkdownCache;
    ///
    /// let mut cache = StreamingMarkdownCache::new();
    /// let mut mirror: Vec<String> = Vec::new();
    /// for text in ["One\n\nTw", "One\n\nTwo\n\nThree"] {
    ///     cache.render_append(text, 80);
    ///     let from = cache.dirty_from();
    ///     mirror.truncate(from);
    ///     mirror.extend(cache.lines()[from..].iter().map(|line| line.text()));
    /// }
    /// assert_eq!(cache.dirty_from(), 2);
    /// assert_eq!(mirror, ["One", "", "Two", "", "Three"]);
    /// ```
    #[must_use]
    pub fn dirty_from(&self) -> usize {
        self.dirty_from.min(self.visible_len)
    }

    /// Record that lines from `start` on may have changed.
    fn mark_dirty(&mut self, start: usize) {
        self.dirty_from = self.dirty_from.min(start);
    }

    /// Drop the lines from `len` on, to draw them again.
    fn truncate_lines(&mut self, len: usize) {
        self.all_lines.truncate(len);
        self.mark_dirty(len);
    }

    /// Consume the cache and return the rendered lines without cloning. They are final, so a tail
    /// shown healed is drawn once more as it was written.
    pub fn take_lines(mut self) -> Vec<Line> {
        if let Some(tail) = self.healed_tail.take() {
            self.draw_tail(&tail);
        }
        self.all_lines.truncate(self.visible_len);
        self.all_lines
    }

    fn update_visible_len(&mut self) {
        let mut len = self.all_lines.len();
        while len > 0 && is_blank_line(self.all_lines.get(len - 1)) {
            len -= 1;
        }
        self.visible_len = len;
    }

    /// Render `text` at `width` columns incrementally, reusing cached prefix blocks and open-fence
    /// highlighted lines whenever possible. Validates the committed prefix hash so arbitrary edits
    /// invalidate safely; output is guaranteed identical to [`render`].
    ///
    /// [`render`]: super::render
    pub fn render(&mut self, text: &str, width: usize) -> &[Line] {
        self.render_inner(text, width, false, false)
    }

    /// [`Self::render`], stabilizing the uncommitted tail while `streaming`.
    pub fn render_streaming(&mut self, text: &str, width: usize, streaming: bool) -> &[Line] {
        self.render_inner(text, width, false, streaming)
    }

    /// Append-only fast path for monotonically growing streams, such as a reply arriving token by token.
    ///
    /// Skips O(L) prefix and open-fence re-hashing when `width` matches and `text.len() >= last_len`,
    /// reducing cumulative streaming work from O(L²) to O(L). Falls back to a full rebuild on width
    /// change or length shrink.
    pub fn render_append(&mut self, text: &str, width: usize) -> &[Line] {
        self.render_inner(text, width, true, false)
    }

    /// [`Self::render_append`], stabilizing the uncommitted tail while `streaming`.
    pub fn render_append_streaming(
        &mut self,
        text: &str,
        width: usize,
        streaming: bool,
    ) -> &[Line] {
        self.render_inner(text, width, true, streaming)
    }

    fn render_inner(
        &mut self,
        text: &str,
        width: usize,
        trust_append_only: bool,
        streaming: bool,
    ) -> &[Line] {
        let width = width.max(1);
        // After `clear` this is 0. A hidden blank line past it has not been shown yet.
        self.dirty_from = self.visible_len;
        let was_streaming = std::mem::replace(&mut self.streaming, streaming);
        if text.is_empty() {
            self.clear();
            self.width = width;
            return self.lines();
        }

        let prefix_valid = if trust_append_only {
            self.width == width
                && text.len() >= self.last_len
                && self.committed_bytes <= text.len()
                && text.is_char_boundary(self.committed_bytes)
        } else {
            self.width == width
                && self.committed_bytes <= text.len()
                && text.is_char_boundary(self.committed_bytes)
                && fnv1a_bytes(&text.as_bytes()[..self.committed_bytes]) == self.committed_hash
        };

        if !prefix_valid {
            self.clear();
            self.width = width;
        } else if text.len() == self.last_len
            && was_streaming == streaming
            && (trust_append_only
                || fnv1a_bytes(&text.as_bytes()[self.committed_bytes..]) == self.last_tail_hash)
        {
            return self.lines();
        }

        // On the non-append path a sliding middle-truncation notice changes the tail while the
        // head prefix stays frozen; never commit past that seam.
        let commit_cap = if trust_append_only {
            None
        } else {
            self.heal_memory = HealMemory::default();
            truncation_seam(text)
        };

        let mut prev_len = self.last_len;
        let mut had_open_fence = self.open_fence.is_some();
        if trust_append_only && had_open_fence {
            if let Some(after_close) = self
                .open_fence
                .as_ref()
                .and_then(|fence| fence.closing_fence_end(text))
            {
                self.open_fence = None;
                if self.append_defines_links(text, after_close, text.len()) {
                    self.start_links();
                }
            } else {
                // Fast path: append-only bytes inside a parser-proven open fence cannot
                // define a reference; extend it in O(delta_lines).
                if self.try_extend_open_fence(text, true) {
                    self.update_visible_len();
                    self.last_len = text.len();
                    self.last_tail_hash = match &self.open_fence {
                        Some(fence) => {
                            fnv1a_continue(fence.cached_hash, &text.as_bytes()[fence.cached_end..])
                        }
                        None => fnv1a_bytes(&text.as_bytes()[self.committed_bytes..]),
                    };
                    return self.lines();
                }
                let start = append_scan_start(text, prev_len);
                if self.append_defines_links(text, start, text.len()) {
                    self.start_links();
                }
            }
        } else if !trust_append_only && self.links.is_none() {
            if !self.seen_ref_def_marker && ref_def::has_candidate(text) {
                self.seen_ref_def_marker = true;
            }
            if self.seen_ref_def_marker && ref_def::has_reference_definitions(text) {
                self.start_links();
            }
        }

        if self.links.is_some() {
            if self.render_with_links(text, commit_cap) {
                return self.lines();
            }
            // Its only definition turned out to be none: back to line-by-line blocks.
            self.clear();
            self.width = width;
            prev_len = 0;
            had_open_fence = false;
        }

        // Advance `committed_bytes` to the last safe complete-block boundary, capped before a
        // sliding middle-truncation seam on the non-append path.
        let tail = &text[self.committed_bytes..];
        let scan_tail = match commit_cap {
            Some(cap) => {
                let limit = cap.saturating_sub(self.committed_bytes);
                if limit > 0 && limit <= tail.len() && tail.is_char_boundary(limit) {
                    &tail[..limit]
                } else {
                    ""
                }
            }
            None => tail,
        };
        self.commit_lines(scan_tail);

        let tail = &text[self.committed_bytes..];
        self.truncate_lines(self.committed_line_count);

        // Only take the open-fence fast path for parser-proven top-level fences (0..=3 leading
        // spaces) while no real reference definition has been found in the document.
        let open_fence = find_open_fence_in_tail(tail).filter(|&(fence_rel, ..)| {
            ref_def::is_top_level_open_fence(text, self.committed_bytes + fence_rel)
        });

        if trust_append_only && !had_open_fence {
            let start = append_scan_start(text, prev_len);
            let end = open_fence.map_or(text.len(), |(fence_rel, ..)| {
                let fence_abs = self.committed_bytes + fence_rel;
                if fence_abs > start {
                    fence_abs.min(text.len())
                } else {
                    start.min(text.len())
                }
            });
            if self.append_defines_links(text, start, end) {
                self.start_links();
                self.render_with_links(text, commit_cap);
                return self.lines();
            }
        }

        let drawn = open_fence.is_some_and(|fence| {
            self.draw_tail(&tail[..fence.0]);
            self.draw_open_fence(tail, fence)
        });
        if !drawn {
            self.draw_shown_tail(tail);
        }
        self.finish(text);
        self.lines()
    }

    fn paint(&self) -> Paint<'_> {
        Paint {
            width: self.width,
            inline_code: self
                .palette
                .as_ref()
                .map_or_else(InlineCodeStyle::default, InlineCodeStyle::from_palette),
            palette: self.palette.as_ref(),
        }
    }

    /// Commit the complete blocks `tail` starts with, one by one.
    fn commit_lines(&mut self, tail: &str) {
        let ends = commit_boundaries(tail, self.committed_list_hang.is_some());
        let Some(&committed) = ends.last() else {
            return;
        };
        let inline_code = self.paint().inline_code;
        self.truncate_lines(self.committed_line_count);
        let mut from = 0;
        for end in ends {
            let source = &tail[from..end];
            let start = self.all_lines.len();
            let hang = self.committed_list_hang;
            self.committed_list_hang =
                render_raw_with_context(source, self.width, hang, inline_code, &mut self.all_lines);
            if !source.trim().is_empty() {
                self.blocks.push(CommittedBlock {
                    bytes: self.committed_bytes + from..self.committed_bytes + end,
                    lines: start..self.all_lines.len(),
                    has_bracket: source.contains('['),
                    gap: false,
                    plain: hang.is_none() && self.committed_list_hang.is_none(),
                });
            }
            from = end;
        }
        self.finish_commit(&tail[..committed]);
    }

    /// Account for `source`, whose lines now end `all_lines`, as committed.
    fn finish_commit(&mut self, source: &str) {
        self.committed_hash = fnv1a_continue(self.committed_hash, source.as_bytes());
        self.committed_bytes += source.len();
        let start = std::mem::replace(&mut self.committed_line_count, self.all_lines.len());
        self.open_fence = None;
        self.heal_memory = HealMemory::default();
        if self.links.is_none()
            && let Some(palette) = &self.palette
        {
            palette.adapt_lines_colors(&mut self.all_lines[start..]);
        }
    }

    /// Switch to the parser's blocks, now that the document has a definition. The lines drawn so far
    /// are kept for the blocks that read the same either way.
    fn start_links(&mut self) {
        let blocks = std::mem::take(&mut self.blocks);
        let lines = std::mem::take(&mut self.all_lines);
        self.uncommit();
        self.links = Some(DocumentLinks::new(blocks, lines));
    }

    /// Render `text` with the definitions it holds; `false` when it holds none.
    fn render_with_links(&mut self, text: &str, commit_cap: Option<usize>) -> bool {
        self.open_fence = None;
        self.truncate_lines(self.committed_line_count);
        let Some(mut links) = self.links.take() else {
            return false;
        };
        let from = self.committed_bytes;
        let limit = commit_cap.map_or(text.len(), |cap| cap.clamp(from, text.len()));
        let mut blocks = std::mem::take(&mut self.blocks);
        let mut lines = std::mem::take(&mut self.all_lines);
        let (end, dirty_from) =
            links.advance(text, from, limit, self.paint(), &mut blocks, &mut lines);
        let has_links = !links.is_empty();
        self.blocks = blocks;
        self.all_lines = lines;
        self.mark_dirty(dirty_from);
        self.committed_line_count = self.all_lines.len();
        self.links = Some(links);
        if !has_links {
            return false;
        }
        if end > from {
            self.finish_commit(&text[from..end]);
        }

        let tail = &text[end..];
        let mut lines = std::mem::take(&mut self.all_lines);
        let fence = self
            .links
            .as_ref()
            .and_then(|links| links.draw_above_fence(tail, self.paint(), &mut lines))
            .and_then(|start| {
                let (_, body, indent, ch, len) = find_open_fence_in_tail(&tail[start..])
                    .filter(|&(fence_rel, ..)| fence_rel == 0)?;
                Some((start, start + body, indent, ch, len))
            });
        self.all_lines = lines;
        if !fence.is_some_and(|fence| self.draw_open_fence(tail, fence)) {
            self.draw_shown_tail(tail);
        }
        self.finish(text);
        true
    }

    /// Draw the uncommitted `tail` outside a cached fence: healed while the reply streams.
    fn draw_shown_tail(&mut self, tail: &str) {
        self.open_fence = None;
        self.healed_tail = None;
        if !self.streaming {
            self.draw_tail(tail);
            return;
        }
        let shown = heal_streaming_tail(tail, &mut self.heal_memory);
        self.draw_tail(&shown);
        if *shown != *tail {
            self.healed_tail = Some(tail.to_owned());
        }
    }

    /// Draw `tail` as it stands after the committed blocks.
    fn draw_tail(&mut self, tail: &str) {
        let mut lines = std::mem::take(&mut self.all_lines);
        lines.truncate(self.committed_line_count);
        self.mark_dirty(self.committed_line_count);
        let paint = self.paint();
        if let Some(links) = &self.links {
            links.draw_tail(tail, paint, &mut lines);
        } else {
            let _ = render_raw_with_context(
                tail,
                self.width,
                self.committed_list_hang,
                paint.inline_code,
                &mut lines,
            );
            paint.adapt_from(&mut lines, self.committed_line_count);
        }
        self.all_lines = lines;
        self.update_visible_len();
    }

    /// Draw the open top-level `fence` that `tail` ends in (see [`find_open_fence_in_tail`]) and cache
    /// its complete lines. `false`, with nothing drawn, for a tree: a new line may move the columns of
    /// those above it, so it has no lines to keep.
    fn draw_open_fence(&mut self, tail: &str, fence: (usize, usize, usize, char, usize)) -> bool {
        let (fence_rel, body_rel, fence_indent, fence_ch, fence_len) = fence;
        let (lang, title) = fence_info(&tail[fence_rel..body_rel]);
        if is_tree_fence(&lang) {
            return false;
        }
        self.healed_tail = None;
        let start = self.all_lines.len();
        let header = render_code_header_with_title(&lang, title.as_deref(), 0, self.width);
        self.all_lines.push(header);
        self.open_fence = Some(OpenFenceCache {
            cached_end: self.committed_bytes + body_rel,
            cached_hash: fnv1a_bytes(&tail.as_bytes()[..body_rel]),
            cached_line_count: self.all_lines.len(),
            fence_indent,
            fence_ch,
            fence_len,
            lang: detect_lang(&lang),
            state: HighlightState::Normal,
        });
        self.draw_fence_lines(&tail[body_rel..], start);
        true
    }

    /// Draw `new`, the text of the open fence after its cached lines, and cache the complete lines in
    /// it. Then fit the colors of all lines from `start` on to the palette.
    fn draw_fence_lines(&mut self, new: &str, start: usize) {
        self.mark_dirty(start);
        let Some(fence) = &mut self.open_fence else {
            return;
        };
        let (indent, lang, width) = (fence.fence_indent, fence.lang, self.width);
        let draw = |line: &str, state: &mut HighlightState, out: &mut Vec<Line>| {
            let spans =
                highlight_code_line_stateful(lang, &strip_fence_indent(line, indent), state);
            out.extend(wrap_code_spans(&spans, 0, width));
        };
        let mut pos = 0;
        while let Some(fl) = next_fence_line(new, pos) {
            let Some(next) = fl.next else { break };
            draw(fl.line, &mut fence.state, &mut self.all_lines);
            pos = next;
        }
        fence.cached_end += pos;
        fence.cached_hash = fnv1a_continue(fence.cached_hash, &new.as_bytes()[..pos]);
        fence.cached_line_count = self.all_lines.len();

        let partial = new[pos..].strip_suffix('\r').unwrap_or(&new[pos..]);
        if is_fence_close(partial, fence.fence_ch, fence.fence_len) {
            self.all_lines.push(render_code_footer(0, width));
        } else if pos < new.len() {
            // The next chunk may change this line, so what it opens is not kept.
            let mut state = fence.state;
            draw(partial, &mut state, &mut self.all_lines);
        }
        if let Some(palette) = &self.palette {
            palette.adapt_lines_colors(&mut self.all_lines[start..]);
        }
    }

    /// Record `text` as what the lines now show.
    fn finish(&mut self, text: &str) {
        self.update_visible_len();
        self.last_len = text.len();
        self.last_tail_hash = fnv1a_bytes(&text.as_bytes()[self.committed_bytes..]);
    }

    /// True when append-only `text` has its first authoritative link reference definition: scans the
    /// newly added outside-fence bytes for `]:` and re-checks the document once a candidate
    /// appears or the marker was already latched. Fence-body-only deltas never reach this.
    fn append_defines_links(&mut self, text: &str, start: usize, end: usize) -> bool {
        let start = start.min(text.len());
        let end = end.min(text.len());
        if self.links.is_some() || start >= end {
            return false;
        }
        if !self.seen_ref_def_marker && ref_def::bytes_have_candidate(&text.as_bytes()[start..end])
        {
            self.seen_ref_def_marker = true;
        }
        self.seen_ref_def_marker && ref_def::has_reference_definitions(text)
    }

    fn try_extend_open_fence(&mut self, text: &str, trust_append_only: bool) -> bool {
        let Some(fence) = &self.open_fence else {
            return false;
        };
        if fence.cached_end > text.len()
            || !text.is_char_boundary(fence.cached_end)
            || (!trust_append_only
                && fnv1a_bytes(&text.as_bytes()[self.committed_bytes..fence.cached_end])
                    != fence.cached_hash)
        {
            self.open_fence = None;
            return false;
        }

        // First scan new complete lines to ensure no closing fence appeared.
        let mut scan = fence.cached_end;
        while let Some(fl) = next_fence_line(text, scan) {
            if is_fence_close(fl.line, fence.fence_ch, fence.fence_len) {
                self.open_fence = None;
                return false;
            }
            let Some(next) = fl.next else { break };
            scan = next;
        }

        // Safe: every new complete line stays inside the open fence.
        let start = fence.cached_line_count;
        let new = &text[fence.cached_end..];
        self.truncate_lines(start);
        self.draw_fence_lines(new, start);
        true
    }
}
