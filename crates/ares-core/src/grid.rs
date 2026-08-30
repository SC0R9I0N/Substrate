//! The terminal screen model: cells, colors, the grid, and scrollback.

use serde::{Deserialize, Serialize};

/// A terminal color. SGR can set the default color, one of the 256 indexed
/// palette colors, or a 24-bit truecolor value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Color {
    /// Use the theme's default fg/bg.
    Default,
    /// One of the 256 palette indices (0-15 are the ANSI colors).
    Indexed(u8),
    /// 24-bit truecolor.
    Rgb(u8, u8, u8),
}

impl Default for Color {
    fn default() -> Self {
        Color::Default
    }
}

/// A single character cell.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Cell {
    pub ch: char,
    pub fg: Color,
    pub bg: Color,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
}

impl Default for Cell {
    fn default() -> Self {
        Cell {
            ch: ' ',
            fg: Color::Default,
            bg: Color::Default,
            bold: false,
            italic: false,
            underline: false,
        }
    }
}

impl Cell {
    /// Reset back to a blank cell while keeping the supplied background, used
    /// when erasing with the current SGR background set.
    pub fn blank_with(attrs: &Attributes) -> Self {
        Cell {
            ch: ' ',
            fg: attrs.fg,
            bg: attrs.bg,
            bold: attrs.bold,
            italic: attrs.italic,
            underline: attrs.underline,
        }
    }
}

/// Current pen attributes applied to printed characters (set by SGR).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Attributes {
    pub fg: Color,
    pub bg: Color,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
}

impl Default for Attributes {
    fn default() -> Self {
        Attributes {
            fg: Color::Default,
            bg: Color::Default,
            bold: false,
            italic: false,
            underline: false,
        }
    }
}

impl Attributes {
    pub fn reset(&mut self) {
        *self = Attributes::default();
    }
}

/// Cursor position, zero-indexed from the top-left of the visible screen.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Cursor {
    pub row: usize,
    pub col: usize,
}

/// The terminal grid: a visible screen of `rows` x `cols` cells, plus a
/// scrollback buffer of lines that have scrolled off the top.
#[derive(Debug)]
pub struct TerminalGrid {
    cols: usize,
    rows: usize,
    /// Visible screen, row-major, length == rows * cols.
    screen: Vec<Cell>,
    /// Lines scrolled off the top, newest last. Each is `cols` wide.
    scrollback: Vec<Vec<Cell>>,
    max_scrollback: usize,
    cursor: Cursor,
    /// Pending wrap: the cursor is "stuck" at the last column and the next
    /// printable should wrap to the next line first (deferred wrap, like xterm).
    wrap_pending: bool,
    pub attrs: Attributes,
}

impl TerminalGrid {
    pub fn new(cols: usize, rows: usize, max_scrollback: usize) -> Self {
        let cols = cols.max(1);
        let rows = rows.max(1);
        TerminalGrid {
            cols,
            rows,
            screen: vec![Cell::default(); cols * rows],
            scrollback: Vec::new(),
            max_scrollback,
            cursor: Cursor::default(),
            wrap_pending: false,
            attrs: Attributes::default(),
        }
    }

    pub fn cols(&self) -> usize {
        self.cols
    }
    pub fn rows(&self) -> usize {
        self.rows
    }
    pub fn cursor(&self) -> Cursor {
        self.cursor
    }
    pub fn scrollback_len(&self) -> usize {
        self.scrollback.len()
    }

    #[inline]
    fn index(&self, row: usize, col: usize) -> usize {
        row * self.cols + col
    }

    /// Borrow the cell at (row, col) on the visible screen.
    pub fn cell(&self, row: usize, col: usize) -> Option<&Cell> {
        if row < self.rows && col < self.cols {
            Some(&self.screen[self.index(row, col)])
        } else {
            None
        }
    }

    /// A scrollback line by index (0 == oldest).
    pub fn scrollback_line(&self, idx: usize) -> Option<&[Cell]> {
        self.scrollback.get(idx).map(|v| v.as_slice())
    }

    /// Print a single character at the cursor, advancing it and wrapping at the
    /// right margin.
    pub fn print(&mut self, ch: char) {
        if self.wrap_pending {
            self.cursor.col = 0;
            self.line_feed();
            self.wrap_pending = false;
        }
        let idx = self.index(self.cursor.row, self.cursor.col);
        self.screen[idx] = Cell {
            ch,
            fg: self.attrs.fg,
            bg: self.attrs.bg,
            bold: self.attrs.bold,
            italic: self.attrs.italic,
            underline: self.attrs.underline,
        };
        if self.cursor.col + 1 >= self.cols {
            // Defer the wrap until the next printable character.
            self.wrap_pending = true;
        } else {
            self.cursor.col += 1;
        }
    }

    /// Carriage return: cursor to column 0.
    pub fn carriage_return(&mut self) {
        self.cursor.col = 0;
        self.wrap_pending = false;
    }

    /// Line feed: move down one row, scrolling if at the bottom.
    pub fn line_feed(&mut self) {
        self.wrap_pending = false;
        if self.cursor.row + 1 >= self.rows {
            self.scroll_up();
        } else {
            self.cursor.row += 1;
        }
    }

    /// Horizontal tab: advance to the next multiple-of-8 column.
    pub fn tab(&mut self) {
        let next = ((self.cursor.col / 8) + 1) * 8;
        self.cursor.col = next.min(self.cols - 1);
        self.wrap_pending = false;
    }

    /// Backspace: move the cursor left one column (no erase).
    pub fn backspace(&mut self) {
        if self.wrap_pending {
            self.wrap_pending = false;
        } else if self.cursor.col > 0 {
            self.cursor.col -= 1;
        }
    }

    /// Scroll the screen up by one line, pushing the top line into scrollback.
    fn scroll_up(&mut self) {
        let top: Vec<Cell> = self.screen[0..self.cols].to_vec();
        self.scrollback.push(top);
        if self.scrollback.len() > self.max_scrollback {
            let overflow = self.scrollback.len() - self.max_scrollback;
            self.scrollback.drain(0..overflow);
        }
        // Shift every row up by one.
        self.screen.copy_within(self.cols.., 0);
        // Clear the new bottom line.
        let start = self.index(self.rows - 1, 0);
        for cell in &mut self.screen[start..start + self.cols] {
            *cell = Cell::blank_with(&self.attrs);
        }
    }

    /// Move the cursor to an absolute (row, col), clamped to the grid.
    pub fn move_to(&mut self, row: usize, col: usize) {
        self.cursor.row = row.min(self.rows - 1);
        self.cursor.col = col.min(self.cols - 1);
        self.wrap_pending = false;
    }

    pub fn move_up(&mut self, n: usize) {
        self.cursor.row = self.cursor.row.saturating_sub(n);
        self.wrap_pending = false;
    }
    pub fn move_down(&mut self, n: usize) {
        self.cursor.row = (self.cursor.row + n).min(self.rows - 1);
        self.wrap_pending = false;
    }
    pub fn move_left(&mut self, n: usize) {
        self.cursor.col = self.cursor.col.saturating_sub(n);
        self.wrap_pending = false;
    }
    pub fn move_right(&mut self, n: usize) {
        self.cursor.col = (self.cursor.col + n).min(self.cols - 1);
        self.wrap_pending = false;
    }

    /// Erase in line. `mode`: 0 = cursor→end, 1 = start→cursor, 2 = whole line.
    pub fn erase_in_line(&mut self, mode: u16) {
        let row = self.cursor.row;
        let (start, end) = match mode {
            0 => (self.cursor.col, self.cols),
            1 => (0, self.cursor.col + 1),
            _ => (0, self.cols),
        };
        for col in start..end {
            let idx = self.index(row, col);
            self.screen[idx] = Cell::blank_with(&self.attrs);
        }
    }

    /// Erase in display. `mode`: 0 = cursor→end, 1 = start→cursor, 2 = all,
    /// 3 = all + scrollback.
    pub fn erase_in_display(&mut self, mode: u16) {
        match mode {
            0 => {
                self.erase_in_line(0);
                for row in (self.cursor.row + 1)..self.rows {
                    self.clear_row(row);
                }
            }
            1 => {
                self.erase_in_line(1);
                for row in 0..self.cursor.row {
                    self.clear_row(row);
                }
            }
            3 => {
                self.scrollback.clear();
                for row in 0..self.rows {
                    self.clear_row(row);
                }
            }
            _ => {
                for row in 0..self.rows {
                    self.clear_row(row);
                }
            }
        }
    }

    fn clear_row(&mut self, row: usize) {
        let start = self.index(row, 0);
        for cell in &mut self.screen[start..start + self.cols] {
            *cell = Cell::blank_with(&self.attrs);
        }
    }

    /// Resize the grid, preserving as much of the current screen as possible.
    pub fn resize(&mut self, cols: usize, rows: usize) {
        let cols = cols.max(1);
        let rows = rows.max(1);
        if cols == self.cols && rows == self.rows {
            return;
        }
        let mut new_screen = vec![Cell::default(); cols * rows];
        for r in 0..rows.min(self.rows) {
            for c in 0..cols.min(self.cols) {
                new_screen[r * cols + c] = self.screen[self.index(r, c)];
            }
        }
        self.screen = new_screen;
        self.cols = cols;
        self.rows = rows;
        self.cursor.row = self.cursor.row.min(rows - 1);
        self.cursor.col = self.cursor.col.min(cols - 1);
        self.wrap_pending = false;
    }

    /// Render the visible screen to plain text (used by tests and debugging).
    pub fn to_text(&self) -> String {
        let mut out = String::with_capacity((self.cols + 1) * self.rows);
        for row in 0..self.rows {
            for col in 0..self.cols {
                out.push(self.screen[self.index(row, col)].ch);
            }
            out.push('\n');
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prints_and_advances_cursor() {
        let mut g = TerminalGrid::new(10, 3, 100);
        for ch in "hi".chars() {
            g.print(ch);
        }
        assert_eq!(g.cell(0, 0).unwrap().ch, 'h');
        assert_eq!(g.cell(0, 1).unwrap().ch, 'i');
        assert_eq!(g.cursor(), Cursor { row: 0, col: 2 });
    }

    #[test]
    fn wraps_at_right_margin() {
        let mut g = TerminalGrid::new(3, 3, 100);
        for ch in "abcd".chars() {
            g.print(ch);
        }
        // "abc" fills row 0, "d" wraps to row 1 col 0.
        assert_eq!(g.cell(0, 0).unwrap().ch, 'a');
        assert_eq!(g.cell(0, 2).unwrap().ch, 'c');
        assert_eq!(g.cell(1, 0).unwrap().ch, 'd');
        assert_eq!(g.cursor(), Cursor { row: 1, col: 1 });
    }

    #[test]
    fn line_feed_scrolls_into_scrollback() {
        let mut g = TerminalGrid::new(4, 2, 100);
        g.print('a');
        g.carriage_return();
        g.line_feed(); // now row 1
        g.print('b');
        g.carriage_return();
        g.line_feed(); // scrolls: row 0 ("a...") goes to scrollback
        assert_eq!(g.scrollback_len(), 1);
        assert_eq!(g.scrollback_line(0).unwrap()[0].ch, 'a');
        // 'b' line is now the top visible row.
        assert_eq!(g.cell(0, 0).unwrap().ch, 'b');
    }

    #[test]
    fn scrollback_caps_at_max() {
        let mut g = TerminalGrid::new(2, 1, 3);
        for i in 0..10 {
            g.print(char::from(b'0' + (i % 10) as u8));
            g.line_feed();
            g.carriage_return();
        }
        assert!(g.scrollback_len() <= 3);
    }

    #[test]
    fn cursor_movement_clamps() {
        let mut g = TerminalGrid::new(5, 5, 100);
        g.move_to(10, 10);
        assert_eq!(g.cursor(), Cursor { row: 4, col: 4 });
        g.move_up(100);
        assert_eq!(g.cursor().row, 0);
    }

    #[test]
    fn erase_in_line_clears_to_end() {
        let mut g = TerminalGrid::new(5, 1, 100);
        for ch in "hello".chars() {
            g.print(ch);
        }
        g.move_to(0, 2);
        g.erase_in_line(0);
        assert_eq!(g.cell(0, 1).unwrap().ch, 'e');
        assert_eq!(g.cell(0, 2).unwrap().ch, ' ');
        assert_eq!(g.cell(0, 4).unwrap().ch, ' ');
    }
}
