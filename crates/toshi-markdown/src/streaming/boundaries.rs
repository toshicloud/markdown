//! Where the line renderer's complete blocks end, so the streaming cache can commit them.

use crate::block::{callout_body_len, split_lines_with_ranges};
use crate::parse::{
    is_horizontal_rule, parse_blockquote, parse_fence_open, parse_heading, parse_ordered_list,
    parse_unordered_list,
};
use crate::table::{
    fence_body_len, interrupts_paragraph, parse_table_header, quoted_fence_body_len, table_body_len,
};

/// The byte offsets right after each `\n`-terminated complete block in `tail`, outside any open
/// fenced code block, active pipe table, or open paragraph. Empty when no safe commit boundary
/// exists yet.
pub(super) fn commit_boundaries(tail: &str, initial_in_list: bool) -> Vec<usize> {
    // Only a `\n`-terminated line can be committed.
    let lines: Vec<(&str, usize)> = split_lines_with_ranges(tail)
        .into_iter()
        .filter(|&(_, _, _, has_nl)| has_nl)
        .map(|(line, _, next_pos, _)| (line, next_pos))
        .collect();

    let m = lines.len();
    let mut ends = Vec::new();
    let mut i = 0usize;
    let mut in_list = initial_in_list;
    while i < m {
        let (line, next_pos) = lines[i];

        // 1. Blank line.
        if line.trim().is_empty() {
            in_list = false;
            ends.push(next_pos);
            i += 1;
            continue;
        }

        // 2. Fenced code block.
        if let Some((_, fch, flen, _)) = parse_fence_open(line) {
            in_list = false;
            let rest = lines[i + 1..].iter().map(|l| l.0);
            if let Some(n) = fence_body_len(rest, fch, flen) {
                i += 1 + n;
                ends.push(lines[i - 1].1);
                continue;
            }
            break;
        }

        // 3. Horizontal rule (checked before tables and lists, matching `render_raw`).
        if is_horizontal_rule(line) {
            in_list = false;
            ends.push(next_pos);
            i += 1;
            continue;
        }

        // 4. ATX heading (checked before tables, matching `render_raw`).
        if parse_heading(line).is_some() {
            in_list = false;
            ends.push(next_pos);
            i += 1;
            continue;
        }

        // 5. GFM pipe table.
        if i + 1 < m && parse_table_header(line, lines[i + 1].0).is_some() {
            in_list = false;
            let rows = lines[i + 2..].iter().map(|l| l.0);
            if let Some(n) = table_body_len(rows) {
                i += 2 + n;
                ends.push(lines[i - 1].1);
                continue;
            }
            break;
        }

        // 6. Blockquote (single-line, callout, or fenced code block inside a blockquote).
        if let Some((depth, inner)) = parse_blockquote(line) {
            in_list = false;
            if let Some((_, fch, flen, _)) = parse_fence_open(inner) {
                let rest = lines[i + 1..].iter().map(|l| l.0);
                if let Some(n) = quoted_fence_body_len(rest, depth, fch, flen) {
                    i += 1 + n;
                    ends.push(lines[i - 1].1);
                    continue;
                }
                break;
            }
            if let Some(body) = callout_body_len(inner, lines[i + 1..].iter().map(|l| l.0), depth) {
                if let Some(n) = body {
                    i += 1 + n;
                    ends.push(lines[i - 1].1);
                    continue;
                }
                break;
            }
            if !line.contains('|') || i + 1 < m {
                ends.push(next_pos);
                i += 1;
                continue;
            }
            break;
        }

        // 7-8. Independent single-line blocks: unordered list, ordered list.
        // Because `render_raw` checks pipe tables before these, a line containing `|` can only be
        // committed once a following complete line has ruled out `parse_table_header`.
        if parse_unordered_list(line) || parse_ordered_list(line).is_some() {
            if !line.contains('|') || i + 1 < m {
                in_list = true;
                ends.push(next_pos);
                i += 1;
                continue;
            }
            break;
        }

        // 9. Paragraph (or indented list continuation): gather consecutive plain lines until a
        //    blank line or another block.
        let cont = in_list && line.bytes().take_while(|&b| b == b' ').count() >= 2;
        let mut j = i + 1;
        while j < m {
            let l = lines[j].0;
            if interrupts_paragraph(l, lines.get(j + 1).map(|next| next.0)) {
                break;
            }
            if cont && l.bytes().take_while(|&b| b == b' ').count() < 2 {
                break;
            }
            j += 1;
        }
        if j < m {
            if !cont {
                in_list = false;
            }
            // The final complete line might itself become the header of a
            // table when a partial delimiter row is completed.
            if j + 1 == m && lines[j].0.contains('|') {
                break;
            }
            ends.push(lines[j - 1].1);
            i = j;
            continue;
        }
        break;
    }

    ends
}
