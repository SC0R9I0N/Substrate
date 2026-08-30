//! CPU-side construction of the vertex mesh for a terminal frame.
//!
//! This is deliberately GPU-free so it can be unit tested. The renderer uploads
//! the resulting [`Vertex`] buffer each frame.

use ares_core::{Color, TerminalGrid};
use bytemuck::{Pod, Zeroable};

use crate::atlas::{GlyphAtlas, GlyphKey};

/// A single textured/solid vertex. Positions are in pixels (top-left origin);
/// the vertex shader converts them to NDC using the screen-size uniform.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct Vertex {
    pub pos: [f32; 2],
    pub uv: [f32; 2],
    pub color: [f32; 4],
    /// 0.0 = solid color quad (background), 1.0 = glyph (sample atlas alpha).
    pub mode: f32,
    pub _pad: [f32; 3],
}

/// The resolved color palette for the active theme.
#[derive(Debug, Clone)]
pub struct Palette {
    pub fg: [f32; 4],
    pub bg: [f32; 4],
    pub cursor: [f32; 4],
    pub ansi: [[f32; 4]; 16],
}

impl Palette {
    /// Resolve a [`Color`] to RGBA, using `is_fg` to pick the default.
    pub fn resolve(&self, color: Color, is_fg: bool) -> [f32; 4] {
        match color {
            Color::Default => {
                if is_fg {
                    self.fg
                } else {
                    self.bg
                }
            }
            Color::Indexed(i) => {
                if (i as usize) < 16 {
                    self.ansi[i as usize]
                } else {
                    xterm256(i)
                }
            }
            Color::Rgb(r, g, b) => rgb_to_f32(r, g, b),
        }
    }
}

impl Default for Palette {
    fn default() -> Self {
        // Catppuccin Mocha defaults, matching themes/dark.toml.
        let c = |r, g, b| rgb_to_f32(r, g, b);
        Palette {
            fg: c(0xcd, 0xd6, 0xf4),
            bg: c(0x1e, 0x1e, 0x2e),
            cursor: c(0xf5, 0xe0, 0xdc),
            ansi: [
                c(0x45, 0x47, 0x5a), // black
                c(0xf3, 0x8b, 0xa8), // red
                c(0xa6, 0xe3, 0xa1), // green
                c(0xf9, 0xe2, 0xaf), // yellow
                c(0x89, 0xb4, 0xfa), // blue
                c(0xf5, 0xc2, 0xe7), // magenta
                c(0x94, 0xe2, 0xd5), // cyan
                c(0xba, 0xc2, 0xde), // white
                c(0x58, 0x5b, 0x70), // bright black
                c(0xf3, 0x8b, 0xa8),
                c(0xa6, 0xe3, 0xa1),
                c(0xf9, 0xe2, 0xaf),
                c(0x89, 0xb4, 0xfa),
                c(0xf5, 0xc2, 0xe7),
                c(0x94, 0xe2, 0xd5),
                c(0xa6, 0xad, 0xc8),
            ],
        }
    }
}

pub fn rgb_to_f32(r: u8, g: u8, b: u8) -> [f32; 4] {
    [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0]
}

/// Approximate the xterm 256-color cube/grayscale for indices 16-255.
fn xterm256(i: u8) -> [f32; 4] {
    if i < 16 {
        return [0.0, 0.0, 0.0, 1.0];
    }
    if i >= 232 {
        let level = 8 + (i - 232) * 10;
        return rgb_to_f32(level, level, level);
    }
    let i = i - 16;
    let r = i / 36;
    let g = (i % 36) / 6;
    let b = i % 6;
    let conv = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
    rgb_to_f32(conv(r), conv(g), conv(b))
}

/// Build the vertex mesh for the visible portion of `grid`.
pub fn build_mesh(grid: &TerminalGrid, atlas: &mut GlyphAtlas, palette: &Palette) -> Vec<Vertex> {
    let (cell_w, cell_h) = atlas.cell_size();
    let (cell_w, cell_h) = (cell_w as f32, cell_h as f32);
    let ascent = atlas.ascent();
    let atlas_w = atlas.width() as f32;
    let atlas_h = atlas.height() as f32;

    let mut verts: Vec<Vertex> = Vec::with_capacity(grid.rows() * grid.cols() * 12);

    for row in 0..grid.rows() {
        for col in 0..grid.cols() {
            let cell = match grid.cell(row, col) {
                Some(c) => *c,
                None => continue,
            };
            let x0 = col as f32 * cell_w;
            let y0 = row as f32 * cell_h;

            // Background quad (only emit if non-default to save vertices).
            if cell.bg != Color::Default {
                let bg = palette.resolve(cell.bg, false);
                push_quad(&mut verts, x0, y0, cell_w, cell_h, [0.0, 0.0, 0.0, 0.0], bg, 0.0);
            }

            // Glyph quad.
            if cell.ch != ' ' && !cell.ch.is_control() {
                let info = atlas.glyph(GlyphKey {
                    ch: cell.ch,
                    bold: cell.bold,
                    italic: cell.italic,
                });
                if info.width > 0 && info.height > 0 {
                    let fg = palette.resolve(cell.fg, true);
                    let baseline = y0 + ascent;
                    let gx = x0 + info.bearing_x;
                    let gy = baseline - info.bearing_y - info.height as f32;
                    let u0 = info.x as f32 / atlas_w;
                    let v0 = info.y as f32 / atlas_h;
                    let u1 = (info.x + info.width) as f32 / atlas_w;
                    let v1 = (info.y + info.height) as f32 / atlas_h;
                    push_quad_uv(
                        &mut verts,
                        gx,
                        gy,
                        info.width as f32,
                        info.height as f32,
                        [u0, v0, u1, v1],
                        fg,
                        1.0,
                    );
                }
            }
        }
    }

    // Cursor block (drawn as a solid quad over the cursor cell).
    let cur = grid.cursor();
    let cx = cur.col as f32 * cell_w;
    let cy = cur.row as f32 * cell_h;
    push_quad(
        &mut verts,
        cx,
        cy,
        cell_w,
        cell_h,
        [0.0, 0.0, 0.0, 0.0],
        palette.cursor,
        0.0,
    );

    verts
}

#[allow(clippy::too_many_arguments)]
fn push_quad(
    verts: &mut Vec<Vertex>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    _uv: [f32; 4],
    color: [f32; 4],
    mode: f32,
) {
    push_quad_uv(verts, x, y, w, h, [0.0, 0.0, 0.0, 0.0], color, mode);
}

#[allow(clippy::too_many_arguments)]
fn push_quad_uv(
    verts: &mut Vec<Vertex>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    uv: [f32; 4],
    color: [f32; 4],
    mode: f32,
) {
    let [u0, v0, u1, v1] = uv;
    let tl = Vertex { pos: [x, y], uv: [u0, v0], color, mode, _pad: [0.0; 3] };
    let tr = Vertex { pos: [x + w, y], uv: [u1, v0], color, mode, _pad: [0.0; 3] };
    let bl = Vertex { pos: [x, y + h], uv: [u0, v1], color, mode, _pad: [0.0; 3] };
    let br = Vertex { pos: [x + w, y + h], uv: [u1, v1], color, mode, _pad: [0.0; 3] };
    verts.extend_from_slice(&[tl, bl, br, tl, br, tr]);
}

#[cfg(test)]
mod tests {
    use super::*;
    use ares_core::VtParser;

    #[test]
    fn palette_resolves_colors() {
        let p = Palette::default();
        assert_eq!(p.resolve(Color::Default, true), p.fg);
        assert_eq!(p.resolve(Color::Indexed(1), true), p.ansi[1]);
        assert_eq!(p.resolve(Color::Rgb(255, 0, 0), true), [1.0, 0.0, 0.0, 1.0]);
    }

    #[test]
    fn mesh_has_vertices_for_text() {
        let mut grid = TerminalGrid::new(10, 3, 100);
        let mut parser = VtParser::new();
        parser.feed(&mut grid, b"hi");
        let mut atlas = GlyphAtlas::new(16.0).unwrap();
        let palette = Palette::default();
        let mesh = build_mesh(&grid, &mut atlas, &palette);
        // At least the cursor quad (6 verts) plus glyphs for 'h' and 'i'.
        assert!(mesh.len() >= 6 * 3);
        // Vertex count is a multiple of 6 (two triangles per quad).
        assert_eq!(mesh.len() % 6, 0);
    }

    #[test]
    fn empty_grid_still_has_cursor() {
        let grid = TerminalGrid::new(5, 2, 100);
        let mut atlas = GlyphAtlas::new(16.0).unwrap();
        let mesh = build_mesh(&grid, &mut atlas, &Palette::default());
        assert_eq!(mesh.len(), 6); // just the cursor quad
    }
}
