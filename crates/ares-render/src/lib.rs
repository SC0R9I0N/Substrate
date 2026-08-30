//! `ares-render` — the GPU renderer for Ares.
//!
//! Rasterizes glyphs with `fontdue` into a [`GlyphAtlas`], builds a per-frame
//! vertex [`mesh`] from a [`ares_core::TerminalGrid`], and draws it with wgpu via
//! [`TerminalRenderer`]. The CPU-side pieces (atlas packing, mesh building,
//! palette resolution) are GPU-free and unit tested.
//!
//! If GPU initialization fails at runtime, the application falls back to a
//! canvas-based renderer in the frontend (see `NOTES.md`).

pub mod atlas;
pub mod context;
pub mod mesh;
pub mod renderer;

pub use atlas::{GlyphAtlas, GlyphInfo, GlyphKey};
pub use context::{RenderSurface, WgpuContext};
pub use mesh::{Palette, Vertex, build_mesh, rgb_to_f32};
pub use renderer::TerminalRenderer;
