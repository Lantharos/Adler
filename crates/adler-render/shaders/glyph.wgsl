struct Frame {
    viewport: vec2<f32>,
    atlas: vec2<f32>,
}

var<immediate> frame: Frame;

@group(0) @binding(0) var atlas: texture_2d<f32>;
@group(0) @binding(1) var atlas_sampler: sampler;

struct GlyphIn {
    @location(0) rect: vec4<f32>,
    @location(1) uv: vec4<f32>,
    @location(2) color: vec4<f32>,
    @location(3) turn: vec4<f32>,
}

struct GlyphOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
}

fn turned(rect: vec4<f32>, corner: vec2<f32>, turn: vec2<f32>) -> vec2<f32> {
    let local = (corner - 0.5) * rect.zw;
    let spun = vec2<f32>(turn.x * local.x - turn.y * local.y, turn.y * local.x + turn.x * local.y);
    return rect.xy + rect.zw * 0.5 + spun;
}

@vertex
fn vs_main(@builtin(vertex_index) index: u32, glyph: GlyphIn) -> GlyphOut {
    let corner = vec2<f32>(f32(index & 1u), f32(index >> 1u));
    let point = turned(glyph.rect, corner, glyph.turn.xy);
    var out: GlyphOut;
    out.position = vec4<f32>(point / frame.viewport * 2.0 - 1.0, 0.0, 1.0);
    out.uv = (glyph.uv.xy + corner * glyph.uv.zw) / frame.atlas;
    out.color = glyph.color;
    return out;
}

@fragment
fn fs_main(glyph: GlyphOut) -> @location(0) vec4<f32> {
    return glyph.color * textureSampleLevel(atlas, atlas_sampler, glyph.uv, 0.0).r;
}
