//! Glyph rasterization and atlas packing using `fontdue`.
//!
//! Glyphs are rasterized to 8-bit coverage and packed left-to-right into a
//! single CPU-side texture buffer (`R8`). The packed buffer is later uploaded to
//! the GPU by [`crate::renderer::TerminalRenderer`]. Keeping the packing on the
//! CPU makes it unit-testable without a GPU.

use std::collections::HashMap;

/// The font bundled with Ares (JetBrains Mono, OFL licensed).
pub const BUNDLED_FONT: &[u8] = include_bytes!("../../../assets/JetBrainsMono-Regular.ttf");

/// Cache key for a rasterized glyph.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GlyphKey {
    pub ch: char,
    pub bold: bool,
    pub italic: bool,
}

/// Where a glyph lives in the atlas and how to place it in a cell.
#[derive(Debug, Clone, Copy)]
pub struct GlyphInfo {
    /// Atlas pixel rect.
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    /// Offset from the cell's pen origin, in pixels.
    pub bearing_x: f32,
    pub bearing_y: f32,
}

/// A packed monochrome glyph atlas.
pub struct GlyphAtlas {
    font: fontdue::Font,
    size_px: f32,
    width: u32,
    height: u32,
    pixels: Vec<u8>,
    glyphs: HashMap<GlyphKey, GlyphInfo>,
    pen_x: u32,
    pen_y: u32,
    row_height: u32,
    cell_w: u32,
    cell_h: u32,
    ascent: f32,
    /// Set true whenever new glyphs were packed since the last GPU upload.
    dirty: bool,
}

impl GlyphAtlas {
    /// Build an atlas for `size_px` from the bundled font.
    pub fn new(size_px: f32) -> anyhow::Result<Self> {
        Self::from_bytes(BUNDLED_FONT, size_px)
    }

    /// Build an atlas from arbitrary font bytes.
    pub fn from_bytes(font_bytes: &[u8], size_px: f32) -> anyhow::Result<Self> {
        let font = fontdue::Font::from_bytes(font_bytes, fontdue::FontSettings::default())
            .map_err(|e| anyhow::anyhow!("failed to parse font: {e}"))?;

        // Derive cell metrics from the font's line metrics and 'M' advance.
        let line = font
            .horizontal_line_metrics(size_px)
            .ok_or_else(|| anyhow::anyhow!("font has no horizontal line metrics"))?;
        let cell_h = (line.ascent - line.descent + line.line_gap).ceil().max(1.0) as u32;
        let m_metrics = font.metrics('M', size_px);
        let cell_w = (m_metrics.advance_width.ceil() as u32).max(1);

        const ATLAS_DIM: u32 = 1024;
        let mut atlas = GlyphAtlas {
            font,
            size_px,
            width: ATLAS_DIM,
            height: ATLAS_DIM,
            pixels: vec![0u8; (ATLAS_DIM * ATLAS_DIM) as usize],
            glyphs: HashMap::new(),
            pen_x: 0,
            pen_y: 0,
            row_height: 0,
            cell_w,
            cell_h,
            ascent: line.ascent,
            dirty: true,
        };
        // Pre-cache printable ASCII so the first frame is cheap.
        for c in 0x20u8..0x7f {
            atlas.glyph(GlyphKey {
                ch: c as char,
                bold: false,
                italic: false,
            });
        }
        Ok(atlas)
    }

    pub fn width(&self) -> u32 {
        self.width
    }
    pub fn height(&self) -> u32 {
        self.height
    }
    pub fn cell_size(&self) -> (u32, u32) {
        (self.cell_w, self.cell_h)
    }
    pub fn ascent(&self) -> f32 {
        self.ascent
    }
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }
    pub fn clear_dirty(&mut self) {
        self.dirty = false;
    }

    /// Look up a glyph, rasterizing and packing it on first use.
    pub fn glyph(&mut self, key: GlyphKey) -> GlyphInfo {
        if let Some(info) = self.glyphs.get(&key) {
            return *info;
        }
        let (metrics, bitmap) = self.font.rasterize(key.ch, self.size_px);
        let gw = metrics.width as u32;
        let gh = metrics.height as u32;

        // Find a slot, wrapping to a new row when needed.
        if self.pen_x + gw > self.width {
            self.pen_x = 0;
            self.pen_y += self.row_height + 1;
            self.row_height = 0;
        }
        // If we've run out of vertical space, overwrite from the top (LRU-free
        // fallback). For a 1024² atlas this is effectively never hit.
        if self.pen_y + gh > self.height {
            self.pen_x = 0;
            self.pen_y = 0;
            self.row_height = 0;
        }

        let (ox, oy) = (self.pen_x, self.pen_y);
        for row in 0..gh {
            for col in 0..gw {
                let src = (row * gw + col) as usize;
                let dst = ((oy + row) * self.width + (ox + col)) as usize;
                if src < bitmap.len() && dst < self.pixels.len() {
                    self.pixels[dst] = bitmap[src];
                }
            }
        }

        self.pen_x += gw + 1;
        self.row_height = self.row_height.max(gh);
        self.dirty = true;

        let info = GlyphInfo {
            x: ox,
            y: oy,
            width: gw,
            height: gh,
            bearing_x: metrics.xmin as f32,
            bearing_y: metrics.ymin as f32,
        };
        self.glyphs.insert(key, info);
        info
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_from_bundled_font() {
        let atlas = GlyphAtlas::new(16.0).expect("atlas");
        let (w, h) = atlas.cell_size();
        assert!(w > 0 && h > 0, "cell metrics should be positive");
    }

    #[test]
    fn caches_glyphs() {
        let mut atlas = GlyphAtlas::new(16.0).expect("atlas");
        let a1 = atlas.glyph(GlyphKey {
            ch: 'A',
            bold: false,
            italic: false,
        });
        let a2 = atlas.glyph(GlyphKey {
            ch: 'A',
            bold: false,
            italic: false,
        });
        assert_eq!(a1.x, a2.x);
        assert_eq!(a1.y, a2.y);
    }

    #[test]
    fn distinct_glyphs_get_distinct_slots() {
        let mut atlas = GlyphAtlas::new(16.0).expect("atlas");
        let a = atlas.glyph(GlyphKey {
            ch: 'A',
            bold: false,
            italic: false,
        });
        let b = atlas.glyph(GlyphKey {
            ch: 'B',
            bold: false,
            italic: false,
        });
        assert!(a.x != b.x || a.y != b.y);
    }
}
