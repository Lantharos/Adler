struct CurveIn {
    @location(0) rect: vec4<f32>,
    @location(1) heights: vec4<f32>,
    @location(2) color: vec4<f32>,
    @location(3) shape: vec4<f32>,
}

struct CurveOut {
    @builtin(position) position: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) @interpolate(flat) width: f32,
    @location(2) @interpolate(flat) heights: vec4<f32>,
    @location(3) @interpolate(flat) color: vec4<f32>,
    @location(4) @interpolate(flat) fill: f32,
    @location(5) @interpolate(flat) clip_params: vec2<f32>,
}

const STEPS_TO_NEAREST: i32 = 3;

@vertex
fn vs_main(@builtin(vertex_index) index: u32, curve: CurveIn) -> CurveOut {
    let corner = vec2<f32>(f32(index & 1u), f32(index >> 1u));
    let point = turned(curve.rect, corner, curve.shape.zw);
    var out: CurveOut;
    out.position = vec4<f32>(point / frame.viewport * 2.0 - 1.0, 0.0, 1.0);
    out.local = corner * curve.rect.zw;
    out.width = curve.rect.z;
    out.heights = curve.heights;
    out.color = curve.color;
    out.fill = curve.shape.x;
    out.clip_params = clip_squircle_params();
    return out;
}

/// How high the curve is and how it rises at a share of its width, going on straight past its ends.
fn height_at(heights: vec4<f32>, share: f32) -> vec2<f32> {
    let t = clamp(share, 0.0, 1.0);
    let first = mix(heights.x, heights.y, t);
    let second = mix(heights.y, heights.z, t);
    let rise = 2.0 * (second - first);
    return vec2<f32>(mix(first, second, t) + rise * (share - t), rise);
}

@fragment
fn fs_main(curve: CurveOut) -> @location(0) vec4<f32> {
    let here = curve.local.x / curve.width;
    let above = height_at(curve.heights, here);
    let below = (curve.local.y - above.x) / length(vec2<f32>(above.y / curve.width, 1.0));
    var share = here;
    var offset = vec2<f32>(0.0, curve.local.y - above.x);
    for (var step = 0; step < STEPS_TO_NEAREST; step++) {
        let nearest = height_at(curve.heights, share);
        offset = vec2<f32>((here - share) * curve.width, curve.local.y - nearest.x);
        let along = vec2<f32>(curve.width, nearest.y);
        share += dot(offset, along) / dot(along, along);
    }
    let line = clamp(curve.heights.w + 0.5 - length(offset), 0.0, 1.0);
    let fill = clamp(0.5 + below, 0.0, 1.0) * curve.fill;
    let strength = line + fill * (1.0 - line * curve.color.a);
    return curve.color * strength * clip_coverage_fast(curve.position.xy, curve.clip_params);
}
