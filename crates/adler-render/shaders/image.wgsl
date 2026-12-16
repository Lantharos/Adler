@group(0) @binding(0) var picture: texture_2d<f32>;
@group(0) @binding(1) var picture_sampler: sampler;

struct ImageIn {
    @location(0) rect: vec4<f32>,
    @location(1) uv: vec4<f32>,
    @location(2) shape: vec4<f32>,
    @location(3) tint: vec4<f32>,
    @location(4) shadow: vec4<f32>,
}

struct ImageOut {
    @builtin(position) position: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) half_size: vec2<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) radius: f32,
    @location(4) opacity: f32,
    @location(5) tint: vec4<f32>,
    @location(6) @interpolate(flat) bounds: vec4<f32>,
    @location(7) @interpolate(flat) blur: vec2<f32>,
    @location(8) @interpolate(flat) per_pixel: vec2<f32>,
}

@vertex
fn vs_main(@builtin(vertex_index) index: u32, image: ImageIn) -> ImageOut {
    let corner = vec2<f32>(f32(index & 1u), f32(index >> 1u));
    let point = turned(image.rect, corner, image.shape.zw);
    let per_pixel = image.uv.zw / max(image.rect.zw, vec2<f32>(1.0));
    let inset = image.shadow.z * per_pixel;
    var out: ImageOut;
    out.position = vec4<f32>(point / frame.viewport * 2.0 - 1.0, 0.0, 1.0);
    out.local = (corner - 0.5) * image.rect.zw;
    out.half_size = image.rect.zw * 0.5;
    out.uv = image.uv.xy + corner * image.uv.zw;
    out.radius = image.shape.x;
    out.opacity = image.shape.y;
    out.tint = image.tint;
    out.bounds = vec4<f32>(image.uv.xy + inset, image.uv.xy + image.uv.zw - inset);
    out.blur = image.shadow.xy;
    out.per_pixel = per_pixel;
    return out;
}

fn alpha(uv: vec2<f32>, bounds: vec4<f32>) -> f32 {
    let inside = all(uv >= bounds.xy) && all(uv <= bounds.zw);
    return select(0.0, textureSampleLevel(picture, picture_sampler, uv, 0.0).a, inside);
}

fn blurred(image: ImageOut) -> f32 {
    let taps = shadow_taps(image.blur);
    var total = 0.0;
    for (var row = -taps.count; row <= taps.count; row++) {
        for (var column = -taps.count; column <= taps.count; column++) {
            let offset = vec2<f32>(f32(column), f32(row)) * taps.step;
            total += shadow_weight(offset, image.blur) * alpha(image.uv + offset * image.per_pixel, image.bounds);
        }
    }
    return min(total / taps.norm, 1.0);
}

@fragment
fn fs_main(image: ImageOut) -> @location(0) vec4<f32> {
    let clip = image.opacity * clip_coverage(image.position.xy);
    let sampled = textureSample(picture, picture_sampler, image.uv);
    if image.blur.x + image.blur.y > 0.0 {
        return image.tint * blurred(image) * clip;
    }
    let coverage = clamp(0.5 - squircle_distance(image.local, image.half_size, image.radius), 0.0, 1.0);
    let color = select(image.tint * sampled.a, sampled, image.tint.r < 0.0);
    return color * coverage * clip;
}
