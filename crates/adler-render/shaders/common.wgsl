struct Frame {
    viewport: vec2<f32>,
    atlas: vec2<f32>,
    fade: vec4<f32>,
    cutout: vec4<f32>,
    clip_rect: vec4<f32>,
    clip_shape: vec4<f32>,
    base: vec4<f32>,
    bridge: vec4<f32>,
    landing: vec4<f32>,
}

var<immediate> frame: Frame;

const CORNER_REACH: f32 = 1.8666667;
const CORNER_CUT: f32 = 0.29289322;

fn turned(rect: vec4<f32>, corner: vec2<f32>, turn: vec2<f32>) -> vec2<f32> {
    let local = (corner - 0.5) * rect.zw;
    let spun = vec2<f32>(turn.x * local.x - turn.y * local.y, turn.y * local.x + turn.x * local.y);
    return rect.xy + rect.zw * 0.5 + spun;
}

fn squircle_params(half_size: vec2<f32>, radius: f32) -> vec2<f32> {
    let limit = min(half_size.x, half_size.y);
    let reach = min(radius * CORNER_REACH, limit);
    if reach <= 0.0 {
        return vec2<f32>(0.0, 2.0);
    }
    let circle = min(radius, limit);
    let n = log(0.5) / log(1.0 - CORNER_CUT * circle / reach);
    return vec2<f32>(reach, n);
}

fn squircle_distance_fast(p: vec2<f32>, half_size: vec2<f32>, params: vec2<f32>) -> f32 {
    let reach = params.x;
    let q = abs(p) - half_size + reach;
    if reach <= 0.0 || q.x <= 0.0 || q.y <= 0.0 {
        let edge = q - reach;
        return max(edge.x, edge.y);
    }
    let n = params.y;
    let o = q / reach;
    let l = pow(pow(o.x, n) + pow(o.y, n), 1.0 / n);
    let slope = pow(o / l, vec2<f32>(n - 1.0));
    return (l - 1.0) * reach / length(slope);
}

fn clip_squircle_params() -> vec2<f32> {
    let radius = frame.clip_shape.x;
    if radius <= 0.0 {
        return vec2<f32>(0.0, 2.0);
    }
    return squircle_params(frame.clip_rect.zw * 0.5, radius);
}

fn clip_coverage_fast(pixel: vec2<f32>, clip_params: vec2<f32>) -> f32 {
    var coverage = 1.0;
    if frame.fade.z > 0.0 {
        coverage *= smoothstep(0.0, frame.fade.z, pixel.y - frame.fade.x);
    }
    if frame.fade.w > 0.0 {
        coverage *= smoothstep(0.0, frame.fade.w, frame.fade.y - pixel.y);
    }
    if frame.cutout.z > 0.0 {
        let half_extent = frame.cutout.zw * 0.5;
        let local = pixel - frame.cutout.xy - half_extent;
        if all(abs(local) < half_extent + 0.5) {
            let params = squircle_params(half_extent, frame.clip_shape.y);
            coverage *= clamp(0.5 + squircle_distance_fast(local, half_extent, params), 0.0, 1.0);
        }
    }
    if clip_params.x <= 0.0 {
        return coverage;
    }
    let half_size = frame.clip_rect.zw * 0.5;
    let offset = pixel - frame.clip_rect.xy - half_size;
    let turn = frame.clip_shape.zw;
    let local = vec2<f32>(turn.x * offset.x + turn.y * offset.y, turn.x * offset.y - turn.y * offset.x);
    return coverage * clamp(0.5 - squircle_distance_fast(local, half_size, clip_params), 0.0, 1.0);
}

const MOST_SHADOW_TAPS: i32 = 4;

struct ShadowTaps {
    count: i32,
    step: f32,
    norm: f32,
}

fn shadow_sigma(blur: vec2<f32>) -> f32 {
    return max(blur.x * 0.5, 0.5);
}

fn shadow_taps(blur: vec2<f32>) -> ShadowTaps {
    let reach = blur.x + blur.y;
    let count = min(i32(ceil(reach)), MOST_SHADOW_TAPS);
    let step = reach / f32(max(count, 1));
    let sigma = shadow_sigma(blur);
    var line = 0.0;
    for (var tap = -count; tap <= count; tap++) {
        let distance = f32(tap) * step / sigma;
        line += exp(-0.5 * distance * distance);
    }
    return ShadowTaps(count, step, line * line);
}

fn shadow_weight(offset: vec2<f32>, blur: vec2<f32>) -> f32 {
    let beyond = max(length(offset) - blur.y, 0.0) / shadow_sigma(blur);
    return exp(-0.5 * beyond * beyond);
}
