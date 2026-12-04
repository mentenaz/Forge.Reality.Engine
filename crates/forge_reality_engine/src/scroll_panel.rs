// SPDX-License-Identifier: GPL-3.0-or-later
//! Text for a side panel that may be wider and longer than the panel: lines
//! wrap, and the body scrolls under a title that stays put.

/// A titled block of text and how far down it has been scrolled. The panel's
/// size is given each time, so the same text follows a resized window.
#[derive(Clone, Debug, Default)]
pub struct ScrollPanel {
    /// The title, then the body.
    lines: Vec<String>,
    /// Wrapped body lines above the view.
    scroll: usize,
}

/// `line` cut into pieces of at most `columns` characters, at spaces where
/// there is one to cut at. Continuations are indented two further than the
/// line itself.
fn wrap(line: &str, columns: usize, out: &mut Vec<String>) {
    let columns = columns.max(1);
    let mut rest: Vec<char> = line.chars().collect();
    let indent = rest.iter().take_while(|&&c| c == ' ').count();
    // Never so deep that nothing fits beside it.
    let hanging = (indent + 2).min(columns / 2);
    let mut prefix = 0;
    while prefix + rest.len() > columns {
        let room = columns - prefix;
        // Cut at the last space that leaves something before it.
        let leading = rest.iter().take_while(|&&c| c == ' ').count();
        let cut = (leading + 1..=room)
            .rev()
            .find(|&at| rest.get(at) == Some(&' '))
            .unwrap_or(room);
        let piece: String = rest.drain(..cut).collect();
        out.push(format!("{:prefix$}{}", "", piece.trim_end()));
        let spaces = rest.iter().take_while(|&&c| c == ' ').count();
        rest.drain(..spaces);
        prefix = hanging;
        if rest.is_empty() {
            return;
        }
    }
    let last: String = rest.into_iter().collect();
    out.push(format!("{:prefix$}{last}", ""));
}

impl ScrollPanel {
    /// A panel showing `lines` from the top; the first is the title.
    pub fn new(lines: Vec<String>) -> Self {
        Self { lines, scroll: 0 }
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    fn body(&self, columns: usize) -> Vec<String> {
        let mut body = Vec::new();
        for line in self.lines.iter().skip(1) {
            wrap(line, columns, &mut body);
        }
        body
    }

    /// Body lines in view, and the furthest the body scrolls, for a panel of
    /// `rows` lines holding `total` wrapped body lines.
    fn extent(total: usize, rows: usize) -> (usize, usize) {
        let under_title = rows.saturating_sub(1);
        if total <= under_title {
            (total, 0)
        } else {
            // One line goes to saying where we are.
            let room = under_title.saturating_sub(1).max(1);
            (room, total.saturating_sub(room))
        }
    }

    /// Scrolls by `by` lines (down is positive) in a panel `columns`
    /// characters wide and `rows` lines high, stopping at the ends.
    pub fn scroll_by(&mut self, by: isize, columns: usize, rows: usize) {
        let (_, furthest) = Self::extent(self.body(columns).len(), rows);
        self.scroll = self
            .scroll
            .min(furthest)
            .saturating_add_signed(by)
            .min(furthest);
    }

    /// The lines to draw in a panel of this size. When not everything fits,
    /// the last line says which part is showing.
    pub fn view(&self, columns: usize, rows: usize) -> Vec<String> {
        let Some(title) = self.lines.first() else {
            return Vec::new();
        };
        let body = self.body(columns);
        let total = body.len();
        let (room, furthest) = Self::extent(total, rows);
        let first = self.scroll.min(furthest);
        let mut view = vec![title.clone()];
        view.extend(body.into_iter().skip(first).take(room));
        if furthest > 0 {
            view.push(format!(
                "-- lines {}-{} of {total}: scroll --",
                first + 1,
                first + room
            ));
        }
        view
    }
}

#[cfg(test)]
mod tests {
    use super::{ScrollPanel, wrap};

    fn wrapped(line: &str, columns: usize) -> Vec<String> {
        let mut out = Vec::new();
        wrap(line, columns, &mut out);
        out
    }

    #[test]
    fn long_lines_wrap_at_spaces_with_a_hanging_indent() {
        assert_eq!(wrapped("short", 10), ["short"]);
        assert_eq!(wrapped("", 10), [""]);
        assert_eq!(
            wrapped("  url: one two three", 12),
            ["  url: one", "    two", "    three"]
        );
        // A word longer than the line is cut.
        assert_eq!(wrapped("abcdefghij", 4), ["abcd", "  ef", "  gh", "  ij"]);
    }

    #[test]
    fn wrapping_keeps_every_character_and_never_overflows() {
        let text = "    for item in order['lines']:  total += item['price'] * item['qty']  # sum";
        for columns in 1..90 {
            let pieces = wrapped(text, columns);
            assert!(
                pieces.iter().all(|piece| piece.chars().count() <= columns),
                "{columns}: {pieces:?}"
            );
            let kept: String = pieces.concat().chars().filter(|&c| c != ' ').collect();
            let all: String = text.chars().filter(|&c| c != ' ').collect();
            assert_eq!(kept, all, "{columns}");
        }
    }

    fn panel(body: usize) -> ScrollPanel {
        let mut lines = vec!["TITLE".to_owned()];
        lines.extend((1..=body).map(|number| format!("line {number}")));
        ScrollPanel::new(lines)
    }

    #[test]
    fn text_that_fits_is_shown_whole_and_does_not_scroll() {
        let mut panel = panel(5);
        panel.scroll_by(100, 40, 6);
        let view = panel.view(40, 6);
        assert_eq!(view.len(), 6);
        assert_eq!(view[1], "line 1");
    }

    #[test]
    fn longer_text_scrolls_under_a_fixed_title_and_stops_at_the_ends() {
        let mut panel = panel(30);
        let rows = 10;
        let top = panel.view(40, rows);
        assert_eq!(top.len(), rows);
        assert_eq!((top[0].as_str(), top[1].as_str()), ("TITLE", "line 1"));
        assert_eq!(top[9], "-- lines 1-8 of 30: scroll --");
        panel.scroll_by(3, 40, rows);
        assert_eq!(panel.view(40, rows)[1], "line 4");
        panel.scroll_by(1000, 40, rows);
        let bottom = panel.view(40, rows);
        assert_eq!(bottom[8], "line 30");
        // Back up takes effect at once, without unwinding the overshoot.
        panel.scroll_by(-1, 40, rows);
        assert_eq!(panel.view(40, rows)[8], "line 29");
        panel.scroll_by(-1000, 40, rows);
        assert_eq!(panel.view(40, rows), top);
        // A taller window shows more and cannot be left scrolled past the end.
        panel.scroll_by(1000, 40, rows);
        assert_eq!(panel.view(40, 100).len(), 31);
    }

    #[test]
    fn an_empty_or_tiny_panel_is_harmless() {
        assert!(ScrollPanel::default().view(40, 10).is_empty());
        let mut panel = panel(30);
        panel.scroll_by(5, 0, 0);
        assert!(!panel.view(0, 0).is_empty());
    }
}
