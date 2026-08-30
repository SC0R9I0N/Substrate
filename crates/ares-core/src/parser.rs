//! VT/ANSI escape sequence parser built on the `vte` crate.
//!
//! [`VtParser`] drives a [`vte::Parser`] and applies the decoded operations to a
//! [`TerminalGrid`], while surfacing out-of-band events (title/CWD changes,
//! bell) to the caller.

use crate::grid::{Color, TerminalGrid};

/// Out-of-band events produced while parsing a chunk of PTY output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TermEvent {
    /// OSC 0/2 — set the window/tab title.
    TitleChanged(String),
    /// OSC 7 — the shell reported its working directory.
    CwdChanged(String),
    /// BEL (0x07).
    Bell,
}

/// Stateful parser that mutates a grid in response to a byte stream.
pub struct VtParser {
    parser: vte::Parser,
}

impl Default for VtParser {
    fn default() -> Self {
        Self::new()
    }
}

impl VtParser {
    pub fn new() -> Self {
        Self {
            parser: vte::Parser::new(),
        }
    }

    /// Feed `bytes` of PTY output, applying them to `grid`. Returns any
    /// out-of-band events that occurred.
    pub fn feed(&mut self, grid: &mut TerminalGrid, bytes: &[u8]) -> Vec<TermEvent> {
        let mut perf = Performer {
            grid,
            events: Vec::new(),
        };
        for &b in bytes {
            self.parser.advance(&mut perf, b);
        }
        perf.events
    }
}

struct Performer<'a> {
    grid: &'a mut TerminalGrid,
    events: Vec<TermEvent>,
}

impl Performer<'_> {
    /// Apply a flat list of SGR numeric parameters to the pen attributes.
    fn apply_sgr(&mut self, params: &[u16]) {
        let attrs = &mut self.grid.attrs;
        let mut i = 0;
        if params.is_empty() {
            attrs.reset();
            return;
        }
        while i < params.len() {
            match params[i] {
                0 => attrs.reset(),
                1 => attrs.bold = true,
                3 => attrs.italic = true,
                4 => attrs.underline = true,
                22 => attrs.bold = false,
                23 => attrs.italic = false,
                24 => attrs.underline = false,
                30..=37 => attrs.fg = Color::Indexed((params[i] - 30) as u8),
                39 => attrs.fg = Color::Default,
                40..=47 => attrs.bg = Color::Indexed((params[i] - 40) as u8),
                49 => attrs.bg = Color::Default,
                90..=97 => attrs.fg = Color::Indexed((params[i] - 90 + 8) as u8),
                100..=107 => attrs.bg = Color::Indexed((params[i] - 100 + 8) as u8),
                38 => {
                    if let Some((color, consumed)) = parse_extended_color(&params[i..]) {
                        attrs.fg = color;
                        i += consumed;
                        continue;
                    }
                }
                48 => {
                    if let Some((color, consumed)) = parse_extended_color(&params[i..]) {
                        attrs.bg = color;
                        i += consumed;
                        continue;
                    }
                }
                _ => {}
            }
            i += 1;
        }
    }
}

/// Parse `38;5;n` (256-color) or `38;2;r;g;b` (truecolor) starting at a `38`/`48`
/// marker. Returns the color and number of params consumed.
fn parse_extended_color(params: &[u16]) -> Option<(Color, usize)> {
    match params.get(1) {
        Some(5) => {
            let idx = *params.get(2)? as u8;
            Some((Color::Indexed(idx), 3))
        }
        Some(2) => {
            let r = *params.get(2)? as u8;
            let g = *params.get(3)? as u8;
            let b = *params.get(4)? as u8;
            Some((Color::Rgb(r, g, b), 5))
        }
        _ => None,
    }
}

impl vte::Perform for Performer<'_> {
    fn print(&mut self, c: char) {
        self.grid.print(c);
    }

    fn execute(&mut self, byte: u8) {
        match byte {
            b'\r' => self.grid.carriage_return(),
            b'\n' | 0x0b | 0x0c => self.grid.line_feed(),
            b'\t' => self.grid.tab(),
            0x08 => self.grid.backspace(),
            0x07 => self.events.push(TermEvent::Bell),
            _ => {}
        }
    }

    fn csi_dispatch(&mut self, params: &vte::Params, _intermediates: &[u8], _ignore: bool, c: char) {
        // Flatten params (first subparam of each) into a Vec.
        let flat: Vec<u16> = params.iter().map(|p| p.first().copied().unwrap_or(0)).collect();
        let first = flat.first().copied().unwrap_or(0);
        let arg = |default: usize| {
            if first == 0 {
                default
            } else {
                first as usize
            }
        };

        match c {
            'A' => self.grid.move_up(arg(1)),
            'B' => self.grid.move_down(arg(1)),
            'C' => self.grid.move_right(arg(1)),
            'D' => self.grid.move_left(arg(1)),
            'G' => {
                let col = arg(1).saturating_sub(1);
                let row = self.grid.cursor().row;
                self.grid.move_to(row, col);
            }
            'd' => {
                let row = arg(1).saturating_sub(1);
                let col = self.grid.cursor().col;
                self.grid.move_to(row, col);
            }
            'H' | 'f' => {
                let row = (flat.first().copied().unwrap_or(1).max(1) as usize) - 1;
                let col = (flat.get(1).copied().unwrap_or(1).max(1) as usize) - 1;
                self.grid.move_to(row, col);
            }
            'J' => self.grid.erase_in_display(first),
            'K' => self.grid.erase_in_line(first),
            'm' => self.apply_sgr(&flat),
            _ => {}
        }
    }

    fn osc_dispatch(&mut self, params: &[&[u8]], _bell_terminated: bool) {
        if params.is_empty() {
            return;
        }
        let code = params[0];
        match code {
            b"0" | b"2" => {
                if let Some(title) = params.get(1) {
                    if let Ok(s) = std::str::from_utf8(title) {
                        self.events.push(TermEvent::TitleChanged(s.to_string()));
                    }
                }
            }
            b"7" => {
                if let Some(uri) = params.get(1) {
                    if let Ok(s) = std::str::from_utf8(uri) {
                        if let Some(path) = parse_file_uri(s) {
                            self.events.push(TermEvent::CwdChanged(path));
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

/// Extract a filesystem path from an OSC 7 `file://host/path` URI.
fn parse_file_uri(uri: &str) -> Option<String> {
    let rest = uri.strip_prefix("file://")?;
    // Strip the host component (everything up to the first '/').
    let path = match rest.find('/') {
        Some(idx) => &rest[idx..],
        None => rest,
    };
    // Percent-decode minimally and normalize a leading "/C:/" to "C:/".
    let decoded = percent_decode(path);
    let normalized = if decoded.len() > 3
        && decoded.as_bytes()[0] == b'/'
        && decoded.as_bytes()[2] == b':'
    {
        decoded[1..].to_string()
    } else {
        decoded
    };
    Some(normalized)
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(b) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(b);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grid::Color;

    fn grid() -> TerminalGrid {
        TerminalGrid::new(20, 5, 100)
    }

    #[test]
    fn plain_text_prints() {
        let mut g = grid();
        let mut p = VtParser::new();
        p.feed(&mut g, b"hello");
        assert_eq!(g.cell(0, 0).unwrap().ch, 'h');
        assert_eq!(g.cell(0, 4).unwrap().ch, 'o');
    }

    #[test]
    fn sgr_sets_foreground_color() {
        let mut g = grid();
        let mut p = VtParser::new();
        // ESC[31m => red foreground.
        p.feed(&mut g, b"\x1b[31mX");
        let cell = g.cell(0, 0).unwrap();
        assert_eq!(cell.fg, Color::Indexed(1));
    }

    #[test]
    fn sgr_sets_bold_and_background() {
        let mut g = grid();
        let mut p = VtParser::new();
        // Bold + blue background (44).
        p.feed(&mut g, b"\x1b[1;44mY");
        let cell = g.cell(0, 0).unwrap();
        assert!(cell.bold);
        assert_eq!(cell.bg, Color::Indexed(4));
    }

    #[test]
    fn sgr_truecolor() {
        let mut g = grid();
        let mut p = VtParser::new();
        // 38;2;10;20;30 => RGB foreground.
        p.feed(&mut g, b"\x1b[38;2;10;20;30mZ");
        let cell = g.cell(0, 0).unwrap();
        assert_eq!(cell.fg, Color::Rgb(10, 20, 30));
    }

    #[test]
    fn sgr_256_color() {
        let mut g = grid();
        let mut p = VtParser::new();
        p.feed(&mut g, b"\x1b[38;5;200mZ");
        assert_eq!(g.cell(0, 0).unwrap().fg, Color::Indexed(200));
    }

    #[test]
    fn sgr_reset_clears_attrs() {
        let mut g = grid();
        let mut p = VtParser::new();
        p.feed(&mut g, b"\x1b[1;31mA\x1b[0mB");
        assert!(g.cell(0, 0).unwrap().bold);
        let b = g.cell(0, 1).unwrap();
        assert!(!b.bold);
        assert_eq!(b.fg, Color::Default);
    }

    #[test]
    fn cursor_position_sequence() {
        let mut g = grid();
        let mut p = VtParser::new();
        // Move to row 3, col 5 (1-indexed) then print.
        p.feed(&mut g, b"\x1b[3;5HX");
        assert_eq!(g.cell(2, 4).unwrap().ch, 'X');
    }

    #[test]
    fn erase_display_clears_screen() {
        let mut g = grid();
        let mut p = VtParser::new();
        p.feed(&mut g, b"hello\x1b[2J");
        assert_eq!(g.cell(0, 0).unwrap().ch, ' ');
    }

    #[test]
    fn osc_sets_title() {
        let mut g = grid();
        let mut p = VtParser::new();
        let events = p.feed(&mut g, b"\x1b]0;My Title\x07");
        assert_eq!(events, vec![TermEvent::TitleChanged("My Title".into())]);
    }

    #[test]
    fn osc7_parses_cwd() {
        let mut g = grid();
        let mut p = VtParser::new();
        let events = p.feed(&mut g, b"\x1b]7;file://host/C:/Users/me\x07");
        assert_eq!(events, vec![TermEvent::CwdChanged("C:/Users/me".into())]);
    }

    #[test]
    fn bell_emits_event() {
        let mut g = grid();
        let mut p = VtParser::new();
        let events = p.feed(&mut g, b"\x07");
        assert_eq!(events, vec![TermEvent::Bell]);
    }
}
