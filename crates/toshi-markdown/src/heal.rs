//! Mid-stream stabilizer for the uncommitted tail of a streaming reply.
//!
//! A streaming reply often ends inside a construct: a table row half typed, a `-` that would turn
//! the paragraph above it into a heading, a `**` nothing closes yet. Drawn as they stand, these
//! show raw markers for a few frames and then jump. [`heal_streaming_tail`] holds back the last line
//! while it is only a marker, and completes the inline constructs the last paragraph ends inside.
//! It runs only while a reply streams; a settled reply is always drawn verbatim.

use std::borrow::Cow;

use super::parse::{
    is_fence_close, is_horizontal_rule, parse_fence_open, parse_heading, strip_up_to_3_spaces,
};
use super::table::{interrupts_paragraph, parse_table_header};

/// A last line longer than this is never a bare block marker.
const MAX_BARE_MARKER: usize = 15;
/// Emphasis runs open at once past this are not completed: each closer looks through them all.
const MAX_OPEN_RUNS: usize = 100;
/// How deep the parentheses of a link's address nest before the parser stops reading them.
const MAX_ADDRESS_DEPTH: usize = 32;

/// What the healer kept from the last tail, for the next one that extends it, so a token costs its
/// own line rather than the whole table or code block above it. Reset it when the tail starts
/// elsewhere or was edited.
#[derive(Clone, Debug, Default)]
pub struct HealMemory {
    /// Offset of the newline ending the last line known to belong to an established table.
    row_end: Option<usize>,
    /// Bytes of complete lines already scanned for code fences.
    scanned: usize,
    /// The fence those lines end inside.
    fence: Option<OpenFence>,
}

#[derive(Clone, Copy, Debug)]
struct OpenFence {
    ch: char,
    len: usize,
    quoted: bool,
}

impl HealMemory {
    /// Whether the last line of `tail`, starting at `start`, is code or opens a code fence.
    fn ends_in_fence(&mut self, tail: &str, start: usize) -> bool {
        if self.scanned > start {
            *self = Self::default();
        }
        for line in tail[self.scanned..start].split_inclusive('\n') {
            self.fence = fence_after(self.fence, line.trim_end_matches(['\n', '\r']));
        }
        self.scanned = start;
        self.fence.is_some() || fence_after(None, &tail[start..]).is_some()
    }
}

/// The fence that is open after `line`, given the one open before it.
fn fence_after(open: Option<OpenFence>, line: &str) -> Option<OpenFence> {
    let inner = line.trim_start_matches([' ', '\t', '>']);
    let quoted = line[..line.len() - inner.len()].contains('>');
    if let Some(fence) = open
        && (quoted || !fence.quoted)
    {
        let body = if fence.quoted {
            inner
        } else {
            line.trim_start()
        };
        return (!is_fence_close(body, fence.ch, fence.len)).then_some(fence);
    }
    let (_, ch, len, _) = parse_fence_open(strip_list_marker(inner))?;
    Some(OpenFence { ch, len, quoted })
}

/// `line` without the bullet or number it starts with.
fn strip_list_marker(line: &str) -> &str {
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    let marker: &[u8] = if digits > 0 { b".)" } else { b"-*+" };
    match line.as_bytes().get(digits) {
        Some(b) if marker.contains(b) && line[digits + 1..].starts_with(' ') => {
            line[digits + 1..].trim_start()
        }
        _ => line,
    }
}

/// The tail of a streaming reply as it should be drawn now. Borrowed, with nothing allocated for the
/// result, unless a construct has to be completed.
pub fn heal_streaming_tail<'a>(tail: &'a str, mem: &mut HealMemory) -> Cow<'a, str> {
    let start = line_start(tail);
    if tail.is_empty() || mem.ends_in_fence(tail, start) {
        return Cow::Borrowed(tail);
    }
    if let Some(end) = partial_table_row(tail, start, mem) {
        return Cow::Borrowed(&tail[..end]);
    }
    heal_prose(tail)
}

fn heal_prose(text: &str) -> Cow<'_, str> {
    let start = line_start(text);
    let line = &text[start..];
    // The text above a held line may itself end mid-construct, so it is still healed.
    let text = if is_bare_marker(line)
        || is_partial_alert(line)
        || is_partial_delimiter_row(text, start)
    {
        &text[..start]
    } else {
        text
    };
    let from = last_paragraph(text, line_start(text));
    let written = &text[from..];
    let words = written.trim_end();
    if words.is_empty() || is_indented_code(written) {
        return Cow::Borrowed(text);
    }
    // Closers go before the space the text ends in: after a line break they would close nothing.
    let space = &written[words.len()..];
    match complete_inline(words, !space.is_empty()) {
        Cow::Borrowed(kept) if kept.len() == words.len() => Cow::Borrowed(text),
        Cow::Borrowed(kept) => {
            let kept = &text[..from + kept.len()];
            // What was hidden may leave a marker bare: `- *` is `- `.
            if is_bare_marker(&kept[line_start(kept)..]) {
                heal_prose(kept)
            } else {
                Cow::Borrowed(kept)
            }
        }
        Cow::Owned(done) => Cow::Owned([&text[..from], &done, space].concat()),
    }
}

/// Where the last line of `text` starts.
fn line_start(text: &str) -> usize {
    text.rfind('\n').map_or(0, |nl| nl + 1)
}

fn is_table_row(line: &str) -> bool {
    strip_up_to_3_spaces(line).starts_with('|')
}

/// Whether `line` holds only what a table's delimiter row is made of, a pipe included.
fn is_delimiter_like(line: &str) -> bool {
    line.contains('|')
        && line
            .bytes()
            .all(|b| matches!(b, b'|' | b':' | b'-' | b' ' | b'\t' | b'\r'))
}

/// Where to cut `text` when its last line is a row still being typed under an established table.
fn partial_table_row(text: &str, start: usize, mem: &mut HealMemory) -> Option<usize> {
    if start == 0 || !is_table_row(&text[start..]) {
        return None;
    }
    let newline = start - 1;
    let mut end = newline;
    // Up through the table's rows, to its delimiter row or to a row known to be under one.
    while mem.row_end != Some(end) {
        let from = line_start(&text[..end]);
        if from == 0 {
            return None;
        }
        let line = &text[from..end];
        let above = &text[line_start(&text[..from - 1])..from - 1];
        if is_delimiter_like(line) && parse_table_header(above, line).is_some() {
            break;
        }
        if !is_table_row(line) {
            return None;
        }
        end = from - 1;
    }
    mem.row_end = Some(newline);
    Some(newline)
}

/// Whether the last line is the delimiter row of a table still being typed under its header.
fn is_partial_delimiter_row(text: &str, start: usize) -> bool {
    if start == 0 || !is_delimiter_like(&text[start..]) {
        return false;
    }
    let header = &text[line_start(&text[..start - 1])..start - 1];
    header.contains('|') && !is_delimiter_like(header)
}

/// Whether `line` is a quote still typing its alert marker: `> [`, `> [!`, `> [!WARN`.
fn is_partial_alert(line: &str) -> bool {
    let Some(quoted) = strip_up_to_3_spaces(line).strip_prefix('>') else {
        return false;
    };
    let inner = quoted.strip_prefix([' ', '\t']).unwrap_or(quoted);
    inner.strip_prefix('[').is_some_and(|name| {
        name.is_empty()
            || name
                .strip_prefix('!')
                .is_some_and(|name| name.chars().all(|c| c.is_alphanumeric() || c == '_'))
    })
}

/// Whether `line` is so far only the marker of a block, with no word of what it opens. A `-` under a
/// paragraph matters most: it reads as the underline that makes the paragraph a heading.
fn is_bare_marker(line: &str) -> bool {
    if line.len() > MAX_BARE_MARKER {
        return false;
    }
    let mut rest = line.trim_start_matches([' ', '\t']);
    let mut quoted = false;
    while let Some(inner) = rest.strip_prefix('>') {
        quoted = true;
        rest = inner.strip_prefix([' ', '\t']).unwrap_or(inner);
    }
    let marker = rest.trim_end_matches([' ', '\t', '\r']);
    if marker.is_empty() {
        return quoted;
    }
    let digits = marker.bytes().take_while(u8::is_ascii_digit).count();
    // What an item starts with before its first word: a task's box, whole or not.
    let item = strip_list_marker(marker);
    marker
        .bytes()
        .all(|b| matches!(b, b'-' | b'*' | b'+' | b'='))
        || (marker.len() <= 6 && marker.bytes().all(|b| b == b'#'))
        || ((1..=9).contains(&digits) && matches!(&marker[digits..], "" | "." | ")"))
        || (item.len() < marker.len()
            && matches!(item, "[" | "[x" | "[X" | "[]" | "[ ]" | "[x]" | "[X]"))
}

/// Where the inline text that `text` ends in starts. No inline construct runs across a blank line, a
/// block of one line or the start of a list item, nor out of a table cell.
fn last_paragraph(text: &str, start: usize) -> usize {
    let mut from = start;
    loop {
        let line = text[from..].split('\n').next().unwrap_or_default();
        if is_table_row(line) {
            let cell = line
                .rmatch_indices('|')
                .find(|&(at, _)| !is_escaped(line, at))
                .map_or(0, |(at, _)| at + 1);
            return from + cell;
        }
        if from == 0 || (!line.trim().is_empty() && interrupts_paragraph(line, None)) {
            return from;
        }
        let above = line_start(&text[..from - 1]);
        if stands_alone(&text[above..from - 1]) {
            return from;
        }
        from = above;
    }
}

/// Whether nothing after `line` can belong to the same paragraph.
fn stands_alone(line: &str) -> bool {
    let line = line.trim_end();
    line.is_empty()
        || is_horizontal_rule(line)
        || parse_heading(line).is_some()
        || is_table_row(line)
        || line.bytes().all(|b| b == b'=')
        || parse_fence_open(line.trim_start_matches([' ', '\t', '>'])).is_some()
}

fn is_indented_code(paragraph: &str) -> bool {
    (paragraph.starts_with("    ") || paragraph.starts_with('\t'))
        && strip_list_marker(paragraph.trim_start()).len() == paragraph.trim_start().len()
}

/// A run of `*`, `_` or `~` that is open.
#[derive(Clone, Copy)]
struct Run {
    ch: u8,
    start: usize,
    end: usize,
    /// How many of its characters are still open, and how many it was written with.
    open: usize,
    written: usize,
    can_close: bool,
    /// Reads as a glob or a product (`*.ts`, `2*3`): it may be closed, and is never completed.
    literal: bool,
}

/// A `[` or `![` that is open.
struct Bracket {
    start: usize,
    image: bool,
    /// The runs open before it. A link or a cut image takes back what its words closed and opened.
    before: Vec<Run>,
}

/// What follows the `](` of a link.
enum Target {
    /// Not a link after all.
    None,
    /// The link ends at this offset.
    Closed(usize),
    /// The text stops inside the address or title: the whole text with the link closed.
    Open(String),
}

/// `text`, the last paragraph without the space it ends in, with what it ends inside completed or
/// hidden. A borrowed result is always a prefix of `text`. `settled` says there was such a space, so
/// a run at the end is all there.
fn complete_inline(text: &str, settled: bool) -> Cow<'_, str> {
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut runs: Vec<Run> = Vec::new();
    let mut brackets: Vec<Bracket> = Vec::new();
    let mut healed = Cow::Borrowed(text);
    let mut address_end = 0;
    let mut last_image = 0..0;
    let mut at = 0;
    while at < len {
        match bytes[at] {
            b'\\' => at += 2,
            b'`' => {
                let Some(end) = code_span_end(bytes, at) else {
                    healed = close_code(text, at);
                    brackets.clear();
                    break;
                };
                at = end;
            }
            b'<' => at = angle_end(bytes, at).unwrap_or(at + 1),
            b':' if bytes[at + 1..].starts_with(b"//") => {
                address_end = text[at..].find(char::is_whitespace).map_or(len, |n| at + n);
                at += 1;
            }
            b'[' => {
                let image = at > 0 && bytes[at - 1] == b'!' && !is_escaped(text, at - 1);
                brackets.push(Bracket {
                    start: at - usize::from(image),
                    image,
                    before: runs.clone(),
                });
                at += 1;
            }
            b']' => {
                at += 1;
                let Some(bracket) = brackets.pop() else {
                    continue;
                };
                if bytes.get(at) != Some(&b'(') {
                    if at == len && !settled && bracket.image {
                        brackets.push(bracket);
                    } else if at == len && last_image == (bracket.start + 1..at - 1) {
                        // A badge whose link is not written yet is drawn as its image.
                        let start = bracket.start;
                        healed = Cow::Owned([&text[..start], &text[start + 1..at - 1]].concat());
                    }
                    continue;
                }
                match link_target(text, at + 1) {
                    Target::None => {}
                    Target::Closed(end) => {
                        // Emphasis in a link's words does not leave them.
                        runs = bracket.before;
                        at = end;
                        if bracket.image {
                            last_image = bracket.start..end;
                            if end == len
                                && let Some(outer) = brackets.last()
                                && outer.start + 1 == bracket.start
                            {
                                let start = outer.start;
                                healed = Cow::Owned([&text[..start], &text[start + 1..]].concat());
                            }
                        }
                    }
                    Target::Open(closed) => {
                        if bracket.image {
                            brackets.push(bracket);
                        } else {
                            runs = bracket.before;
                            healed = Cow::Owned(closed);
                            brackets.clear();
                        }
                        break;
                    }
                }
            }
            ch @ (b'*' | b'_' | b'~') => {
                let start = at;
                at += run_len(bytes, at);
                let num = at - start;
                let at_end = !settled && at == len;
                if ch == b'~' && num != 2 && !(at_end && num == 1) {
                    continue;
                }
                let (can_open, can_close) = flanking(text, start, at);
                let left = if can_close {
                    close_runs(&mut runs, ch, num, can_open, at_end)
                } else {
                    num
                };
                if left == 0 {
                    continue;
                }
                let before = text[..start].chars().next_back();
                if at_end {
                    // Not all there yet: what it opens or closes is not written.
                    let in_word =
                        ch != b'~' && before.is_some_and(|c| c.is_alphanumeric() || c == '_');
                    if left < num || num > 1 || !runs.is_empty() || in_word {
                        healed = Cow::Borrowed(&text[..at - left]);
                    }
                    continue;
                }
                // Written to close the run that is open, where it cannot (`**a: ** b`): both are text.
                let meant = if can_open {
                    before.is_some_and(|c| !c.is_whitespace() && !matches!(c, '(' | '[' | '{'))
                } else {
                    num > 1
                };
                let same = runs.iter().rposition(|run| run.ch == ch && run.open == num);
                if let Some(same) = same.filter(|_| !can_close && meant) {
                    runs.remove(same);
                } else if can_open
                    && runs.len() < MAX_OPEN_RUNS
                    && !(ch == b'_' && at < address_end)
                {
                    runs.push(Run {
                        ch,
                        start,
                        end: at,
                        open: left,
                        written: num,
                        can_close,
                        literal: reads_literal(text, start, at),
                    });
                }
            }
            _ => at += 1,
        }
    }
    // An image shows once its address is whole, and the `[` of the badge it stands in with it.
    if let Some(image) = brackets.iter().position(|bracket| bracket.image) {
        let mut cut = brackets[image].start;
        if image > 0 && brackets[image - 1].start + 1 == cut {
            cut -= 1;
        }
        runs = brackets.swap_remove(image).before;
        healed = Cow::Borrowed(&text[..cut]);
    }
    close_opened(healed, &runs)
}

/// `text` with its open runs closed before the space it ends in, the last opened first.
fn close_opened<'a>(text: Cow<'a, str>, runs: &[Run]) -> Cow<'a, str> {
    let mut words = text.trim_end().len();
    let mut kept = text.len();
    let mut closers = String::new();
    for run in runs.iter().rev() {
        if closers.is_empty() && run.end >= words {
            // Nothing is left after it: closing it would draw its characters.
            words = text[..run.start].trim_end().len();
            kept = run.start;
        } else if !run.literal {
            closers.extend(std::iter::repeat_n(char::from(run.ch), run.open));
        }
    }
    if closers.is_empty() {
        return match text {
            Cow::Borrowed(text) => Cow::Borrowed(&text[..kept]),
            Cow::Owned(text) => Cow::Owned(text[..kept].to_owned()),
        };
    }
    // A backslash still waiting for its character would take the first closer for it.
    let end = words - usize::from(is_escaped(&text, words));
    Cow::Owned([&text[..end], &closers, &text[words..kept]].concat())
}

/// Whether an odd number of backslashes stands right before `at`.
fn is_escaped(text: &str, at: usize) -> bool {
    let before = &text.as_bytes()[..at];
    before.iter().rev().take_while(|&&b| b == b'\\').count() % 2 == 1
}

/// How many times the byte at `at` repeats from there.
fn run_len(bytes: &[u8], at: usize) -> usize {
    bytes[at..].iter().take_while(|&&b| b == bytes[at]).count()
}

/// The end of the code span whose backticks open at `at`; `None` when nothing closes it.
fn code_span_end(bytes: &[u8], at: usize) -> Option<usize> {
    let ticks = run_len(bytes, at);
    let mut from = at + ticks;
    loop {
        from += bytes[from..].iter().position(|&b| b == b'`')?;
        let run = run_len(bytes, from);
        from += run;
        if run == ticks {
            return Some(from);
        }
    }
}

/// The code span opened at `at` closed; what is written of its closing run is completed.
fn close_code(text: &str, at: usize) -> Cow<'_, str> {
    let bytes = text.as_bytes();
    let ticks = run_len(bytes, at);
    // The backticks alone open nothing yet.
    if at + ticks == bytes.len() {
        return Cow::Borrowed(&text[..at]);
    }
    let last = bytes.iter().rev().take_while(|&&b| b == b'`').count();
    let spaced = bytes[at + ticks] == b' ';
    let mut closed = text.to_owned();
    if last > 0 && last < ticks && (!spaced || bytes[bytes.len() - last - 1] == b' ') {
        closed.push_str(&"`".repeat(ticks - last));
    } else {
        // A backtick at the end that is the code's own stands apart from the run that closes it.
        if last > 0 || spaced {
            closed.push(' ');
        }
        closed.push_str(&"`".repeat(ticks));
    }
    Cow::Owned(closed)
}

/// The end of a tag or an address in angle brackets opening at `at`.
fn angle_end(bytes: &[u8], at: usize) -> Option<usize> {
    let first = *bytes.get(at + 1)?;
    if !first.is_ascii_alphabetic() && first != b'/' {
        return None;
    }
    let end = at
        + 2
        + bytes[at + 2..]
            .iter()
            .position(|b| matches!(b, b'<' | b'>'))?;
    (bytes[end] == b'>').then_some(end + 1)
}

/// The address and title after a link's `](`. An unfinished title is left out, and as many
/// parentheses close as the address opened.
fn link_target(text: &str, from: usize) -> Target {
    let bytes = text.as_bytes();
    let len = bytes.len();
    let skip_space = |at: usize| len - text[at..].trim_start().len();
    let mut at = skip_space(from);
    let mut depth = 0;
    if bytes.get(at) == Some(&b'<') {
        match text[at..].find(['>', '\n']) {
            None => return Target::Open([text, ">)"].concat()),
            Some(n) if bytes[at + n] == b'\n' => return Target::None,
            Some(n) => at += n + 1,
        }
    } else {
        while at < len && !bytes[at].is_ascii_whitespace() {
            match bytes[at] {
                b'\\' => at += 1,
                b'(' => depth += 1,
                b')' if depth == 0 => break,
                b')' => depth -= 1,
                _ => {}
            }
            if depth > MAX_ADDRESS_DEPTH {
                return Target::None;
            }
            at += 1;
        }
    }
    if at >= len {
        let address = &text[..len - usize::from(is_escaped(text, len))];
        return Target::Open([address, &")".repeat(depth + 1)].concat());
    }
    if depth > 0 {
        return Target::None;
    }
    let address = at;
    at = skip_space(at);
    if at > address
        && let Some(quote @ (b'"' | b'\'' | b'(')) = bytes.get(at).copied()
    {
        let close = if quote == b'(' {
            ')'
        } else {
            char::from(quote)
        };
        at = text[at + 1..]
            .match_indices(close)
            .map(|(n, _)| at + 1 + n)
            .find(|&end| !is_escaped(text, end))
            .map_or(len, |end| skip_space(end + 1));
    }
    match bytes.get(at) {
        None => Target::Open([&text[..address], ")"].concat()),
        Some(b')') => Target::Closed(at + 1),
        Some(_) => Target::None,
    }
}

/// Whether the run of one delimiter in `start..end` can open and can close emphasis.
fn flanking(text: &str, start: usize, end: usize) -> (bool, bool) {
    let before = text[..start].chars().next_back();
    let after = text[end..].chars().next();
    let space = |c: Option<char>| c.is_none_or(char::is_whitespace);
    let punct = |c: Option<char>| c.is_some_and(|c| !c.is_alphanumeric() && !c.is_whitespace());
    let left = !space(after) && (!punct(after) || space(before) || punct(before));
    let right = !space(before) && (!punct(before) || space(after) || punct(after));
    if text.as_bytes()[start] == b'_' {
        (
            left && (!right || punct(before)),
            right && (!left || punct(after)),
        )
    } else {
        (left, right)
    }
}

/// Whether a run that can open reads as no emphasis: a glob's (`*.ts`), a product's (`2*3`), `"*"`.
fn reads_literal(text: &str, start: usize, end: usize) -> bool {
    let before = text[..start].chars().next_back().unwrap_or(' ');
    let mut following = text[end..].chars();
    let after = following.next().unwrap_or(' ');
    let single = end - start == 1;
    if matches!(after, ')' | ']' | '}' | '|' | ',' | ';') {
        return true;
    }
    // A longer run before a slash is bold (`**/compact`), unless a glob goes on.
    if after == '/' && (single || following.next() == Some('*')) {
        return true;
    }
    let underscore = text.as_bytes()[start] == b'_';
    if single && (matches!(after, '.' | ':' | '!' | '?' | '=') || (underscore && after == '(')) {
        return true;
    }
    if before.is_ascii_digit() || (single && before.is_ascii_alphabetic()) {
        return after.is_alphanumeric();
    }
    let word = |c: char| c.is_alphanumeric() || c.is_whitespace();
    !word(before)
        && !matches!(before, '(' | '[' | '{' | '>' | '|' | '*' | '_' | '~')
        && !word(after)
}

/// Closes what `runs` holds with a run of `num`; how many of its characters are left.
fn close_runs(runs: &mut Vec<Run>, ch: u8, num: usize, can_open: bool, at_end: bool) -> usize {
    let mut left = num;
    let mut i = runs.len();
    while i > 0 && left > 0 {
        let run = &mut runs[i - 1];
        // The specification's rule of three: a run that may do both pairs with no other of such a sum.
        let blocked = if ch == b'~' {
            num != run.open && !at_end
        } else {
            (can_open || run.can_close)
                && !num.is_multiple_of(3)
                && (run.written + num).is_multiple_of(3)
        };
        if run.ch != ch || blocked {
            i -= 1;
            continue;
        }
        let used = left.min(run.open).min(2);
        left -= used;
        run.open -= used;
        // What was opened inside it and not closed is text.
        if run.open == 0 {
            i -= 1;
        }
        runs.truncate(i);
    }
    left
}
