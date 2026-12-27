/// Split `text` into `(line_without_crlf, start_byte, end_byte_including_nl, has_nl)` tuples.
pub(crate) fn split_lines_with_ranges(text: &str) -> Vec<(&str, usize, usize, bool)> {
    let mut lines = Vec::new();
    let bytes = text.as_bytes();
    let mut pos = 0usize;
    while pos < bytes.len() {
        if let Some(rel_nl) = bytes[pos..].iter().position(|&b| b == b'\n') {
            let line_end = pos + rel_nl;
            let line = text[pos..line_end]
                .strip_suffix('\r')
                .unwrap_or(&text[pos..line_end]);
            let next_pos = line_end + 1;
            lines.push((line, pos, next_pos, true));
            pos = next_pos;
        } else {
            let line = text[pos..].strip_suffix('\r').unwrap_or(&text[pos..]);
            lines.push((line, pos, bytes.len(), false));
            break;
        }
    }
    lines
}

/// Document-wide parsing (needed for reference links) skips the whitespace
/// between top-level blocks. Preserve the same single separator as the line
/// renderer, without interpreting gaps inside lists, quotes or fenced code.
#[derive(Default)]
pub(super) struct BlockGaps {
    depth: usize,
    previous_end: Option<usize>,
}

impl BlockGaps {
    pub(super) fn before(
        &mut self,
        text: &str,
        event: &pulldown_cmark::Event<'_>,
        range: &std::ops::Range<usize>,
    ) -> bool {
        use pulldown_cmark::Event;
        let separated = self.depth == 0
            && self.previous_end.is_some_and(|end| {
                text.get(end..range.start)
                    .is_some_and(|gap| gap.lines().any(|line| line.trim().is_empty()))
            });
        match event {
            Event::Start(_) => self.depth += 1,
            Event::End(_) => self.depth -= 1,
            _ => {}
        }
        if self.depth == 0 {
            self.previous_end = Some(range.end);
        }
        separated
    }
}
