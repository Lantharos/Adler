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
    @location(2) @interpolate(flat) bounds: vec4<f32>,
    @location(3) @interpolate(flat) blur: vec2<f32>,
}

@vertex
fn vs_main(@builtin(vertex_index) index: u32, glyph: GlyphIn) -> GlyphOut {
    let corner = vec2<f32>(f32(index & 1u), f32(index >> 1u));
    let point = turned(glyph.rect, corner, glyph.turn.xy);
    let reach = ceil(glyph.turn.z + glyph.turn.w);
    var out: GlyphOut;
    out.position = vec4<f32>(point / frame.viewport * 2.0 - 1.0, 0.0, 1.0);
    out.uv = glyph.uv.xy + corner * glyph.uv.zw;
    out.color = glyph.color;
    out.bounds = vec4<f32>(glyph.uv.xy + reach, glyph.uv.xy + glyph.uv.zw - reach);
    out.blur = glyph.turn.zw;
    return out;
}

fn mask(texel: vec2<f32>, bounds: vec4<f32>) -> f32 {
    let inside = all(texel >= bounds.xy) && all(texel <= bounds.zw);
    return select(0.0, textureSampleLevel(atlas, atlas_sampler, texel / frame.atlas, 0.0).r, inside);
}

fn blurred(center: vec2<f32>, bounds: vec4<f32>, blur: vec2<f32>) -> f32 {
    let taps = shadow_taps(blur);
    var total = 0.0;
    for (var row = -taps.count; row <= taps.count; row++) {
        for (var column = -taps.count; column <= taps.count; column++) {
            let offset = vec2<f32>(f32(column), f32(row)) * taps.step;
            total += shadow_weight(offset, blur) * mask(center + offset, bounds);
        }
    }
    return min(total / taps.norm, 1.0);
}

@fragment
fn fs_main(glyph: GlyphOut) -> @location(0) vec4<f32> {
    let clip = clip_coverage(glyph.position.xy);
    if glyph.blur.x + glyph.blur.y > 0.0 {
        return glyph.color * blurred(glyph.uv, glyph.bounds, glyph.blur) * clip;
    }
    return glyph.color * textureSampleLevel(atlas, atlas_sampler, glyph.uv / frame.atlas, 0.0).r * clip;
}
