use crate::inline::spans_width;
use crate::types::{Color, Span, Style};

#[derive(Clone, Debug)]
pub(crate) struct ListState {
    pub(super) ordered_next: Option<u64>,
}

#[derive(Clone, Debug)]
pub(crate) struct PendingListItem {
    pub(super) level: usize,
    pub(super) ordered_number: Option<u64>,
    pub(super) task: Option<bool>,
    pub(super) emitted: bool,
}

impl PendingListItem {
    pub(super) fn prefixes(
        &self,
        blockquote_depth: usize,
        marker_fg: Color,
    ) -> (Vec<Span>, Vec<Span>) {
        let mut first = Vec::new();
        if blockquote_depth > 0 {
            first.push(Span::owned(
                "▎ ".repeat(blockquote_depth),
                Style::fg(Color::Grey),
            ));
        }
        if self.level > 0 {
            first.push(Span::owned("  ".repeat(self.level), Style::default()));
        }
        match self.task {
            Some(true) => first.push(Span::borrowed("✓ ", Style::fg(Color::Green))),
            Some(false) => first.push(Span::borrowed("☐ ", Style::fg(Color::Grey))),
            None => {
                if let Some(num) = self.ordered_number {
                    first.push(Span::owned(format!("{num}. "), Style::fg(marker_fg)));
                } else {
                    let bullet = match self.level % 3 {
                        0 => "• ",
                        1 => "◦ ",
                        _ => "▪ ",
                    };
                    first.push(Span::borrowed(bullet, Style::fg(marker_fg)));
                }
            }
        }
        let mut cont = Vec::new();
        if blockquote_depth > 0 {
            cont.push(Span::owned(
                "▎ ".repeat(blockquote_depth),
                Style::fg(Color::Grey),
            ));
        }
        let marker_width = spans_width(&first).saturating_sub(if blockquote_depth > 0 {
            blockquote_depth * 2
        } else {
            0
        });
        cont.push(Span::owned(" ".repeat(marker_width), Style::default()));
        (first, cont)
    }
}
