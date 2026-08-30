// Terminal cell shader.
//
// Vertices arrive in pixel coordinates (top-left origin). The vertex shader maps
// them to clip space using the screen-size uniform. The fragment shader either
// outputs a solid color (mode == 0, backgrounds/cursor) or modulates the color
// by the glyph atlas coverage (mode == 1, foreground glyphs).

struct Uniforms {
    screen: vec2<f32>,
    _pad: vec2<f32>,
};

@group(0) @binding(0) var<uniform> uniforms: Uniforms;
@group(0) @binding(1) var atlas_tex: texture_2d<f32>;
@group(0) @binding(2) var atlas_sampler: sampler;

struct VertexInput {
    @location(0) pos: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) mode: f32,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) mode: f32,
};

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    // Pixel -> NDC. y is flipped (screen origin is top-left).
    let ndc_x = (in.pos.x / uniforms.screen.x) * 2.0 - 1.0;
    let ndc_y = 1.0 - (in.pos.y / uniforms.screen.y) * 2.0;
    out.clip_position = vec4<f32>(ndc_x, ndc_y, 0.0, 1.0);
    out.uv = in.uv;
    out.color = in.color;
    out.mode = in.mode;
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    if (in.mode < 0.5) {
        // Solid quad (background / cursor).
        return in.color;
    }
    // Glyph: the atlas stores coverage in the red channel.
    let coverage = textureSample(atlas_tex, atlas_sampler, in.uv).r;
    return vec4<f32>(in.color.rgb, in.color.a * coverage);
}
