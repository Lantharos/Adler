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
    @location(1) @interpolate(flat) half_size: vec2<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) @interpolate(flat) squircle: vec2<f32>,
    @location(4) @interpolate(flat) opacity: f32,
    @location(5) @interpolate(flat) tint: vec4<f32>,
    @location(6) @interpolate(flat) bounds: vec4<f32>,
    @location(7) @interpolate(flat) blur: vec2<f32>,
    @location(8) @interpolate(flat) per_pixel: vec2<f32>,
    @location(9) @interpolate(flat) tap_info: vec3<f32>,
    @location(10) @interpolate(flat) clip_params: vec2<f32>,
    @location(11) @interpolate(flat) pixelated: f32,
}

@vertex
fn vs_main(@builtin(vertex_index) index: u32, image: ImageIn) -> ImageOut {
    let corner = vec2<f32>(f32(index & 1u), f32(index >> 1u));
    let point = turned(image.rect, corner, image.shape.zw);
    let half_size = image.rect.zw * 0.5;
    let per_pixel = image.uv.zw / max(image.rect.zw, vec2<f32>(1.0));
    let inset = image.shadow.z * per_pixel;
    let blur = image.shadow.xy;
    var tap_info = vec3<f32>(0.0, 1.0, 1.0);
    if blur.x + blur.y > 0.0 {
        let taps = shadow_taps(blur);
        tap_info = vec3<f32>(f32(taps.count), taps.step, taps.norm);
    }
    var out: ImageOut;
    out.position = vec4<f32>(point / frame.viewport * 2.0 - 1.0, 0.0, 1.0);
    out.local = (corner - 0.5) * image.rect.zw;
    out.half_size = half_size;
    out.uv = image.uv.xy + corner * image.uv.zw;
    out.squircle = squircle_params(half_size, image.shape.x);
    out.opacity = image.shape.y;
    out.tint = image.tint;
    out.bounds = vec4<f32>(image.uv.xy + inset, image.uv.xy + image.uv.zw - inset);
    out.blur = blur;
    out.per_pixel = per_pixel;
    out.tap_info = tap_info;
    out.clip_params = clip_squircle_params();
    out.pixelated = image.shadow.w;
    return out;
}

fn alpha(uv: vec2<f32>, bounds: vec4<f32>) -> f32 {
    if !(all(uv >= bounds.xy) && all(uv <= bounds.zw)) {
        return 0.0;
    }
    return textureSampleLevel(picture, picture_sampler, uv, 0.0).a;
}

fn blurred(image: ImageOut) -> f32 {
    let count = i32(image.tap_info.x);
    let step = image.tap_info.y;
    let norm = image.tap_info.z;
    var total = 0.0;
    for (var row = -count; row <= count; row++) {
        for (var column = -count; column <= count; column++) {
            let offset = vec2<f32>(f32(column), f32(row)) * step;
            total += shadow_weight(offset, image.blur) * alpha(image.uv + offset * image.per_pixel, image.bounds);
        }
    }
    return min(total / norm, 1.0);
}

fn sharpened(uv: vec2<f32>, per_pixel: vec2<f32>) -> vec2<f32> {
    let size = vec2<f32>(textureDimensions(picture));
    let texel = uv * size;
    let seam = round(texel);
    let step = min(per_pixel * size, vec2<f32>(1.0));
    return (seam + clamp((texel - seam) / step, vec2<f32>(-0.5), vec2<f32>(0.5))) / size;
}

@fragment
fn fs_main(image: ImageOut) -> @location(0) vec4<f32> {
    let clip = image.opacity * clip_coverage_fast(image.position.xy, image.clip_params);
    var uv = image.uv;
    if image.pixelated > 0.0 {
        uv = sharpened(uv, image.per_pixel);
    }
    let sampled = textureSample(picture, picture_sampler, uv);
    if image.blur.x + image.blur.y > 0.0 {
        return image.tint * blurred(image) * clip;
    }
    let coverage = clamp(0.5 - squircle_distance_fast(image.local, image.half_size, image.squircle), 0.0, 1.0);
    let color = select(image.tint * sampled.a, sampled, image.tint.r < 0.0);
    return color * coverage * clip;
}
