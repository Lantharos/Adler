struct QuadIn {
    @location(0) rect: vec4<f32>,
    @location(1) color: vec4<f32>,
    @location(2) border_color: vec4<f32>,
    @location(3) shape: vec4<f32>,
}

struct QuadOut {
    @builtin(position) position: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) @interpolate(flat) half_size: vec2<f32>,
    @location(2) @interpolate(flat) color: vec4<f32>,
    @location(3) @interpolate(flat) border_color: vec4<f32>,
    @location(4) @interpolate(flat) shape: vec2<f32>,
    @location(5) @interpolate(flat) squircles: vec4<f32>,
    @location(6) @interpolate(flat) clip_params: vec2<f32>,
    @location(7) strength: f32,
}

@vertex
fn vs_main(@builtin(vertex_index) index: u32, quad: QuadIn) -> QuadOut {
    let corner = vec2<f32>(f32(index & 1u), f32(index >> 1u));
    let point = turned(quad.rect, corner, quad.shape.zw);
    var half_size = quad.rect.zw * 0.5;
    var local = (corner - 0.5) * quad.rect.zw;
    let radius = quad.shape.x;
    let border = quad.shape.y;
    var outer = vec2<f32>(0.0, 2.0);
    var inner = vec2<f32>(0.0, 2.0);
    if radius < 0.0 {
        let extension = frame.bridge.xy * frame.base.w * 0.5;
        half_size -= abs(extension);
        local += extension;
        outer = squircle_params(half_size, -1.0 - radius);
        inner = squircle_params(vec2<f32>(frame.landing.z, frame.base.y), frame.base.x);
    } else {
        if border < 0.0 {
            outer = squircle_params(half_size + border, radius);
        } else {
            outer = squircle_params(half_size, radius);
            if border > 0.0 {
                inner = squircle_params(half_size - border, max(radius - border, 0.0));
            }
        }
    }
    var out: QuadOut;
    out.position = vec4<f32>(point / frame.viewport * 2.0 - 1.0, 0.0, 1.0);
    out.local = local;
    out.half_size = half_size;
    out.color = quad.color;
    out.border_color = quad.border_color;
    out.shape = quad.shape.xy;
    out.squircles = vec4<f32>(outer, inner);
    out.clip_params = clip_squircle_params();
    out.strength = 1.0;
    if border == 0.0 && any(quad.border_color.xy != vec2<f32>(0.0)) {
        out.strength = 0.5 + dot(corner - 0.5, quad.border_color.xy);
    }
    return out;
}

fn fuse(a: f32, b: f32, softness: f32) -> f32 {
    let s = max(softness, 1e-4);
    let overlap = max(s - abs(a - b), 0.0);
    return min(a, b) - overlap * overlap * 0.25 / s;
}

fn joined_panel(quad: QuadOut, edge: f32, border: f32) -> vec4<f32> {
    let axis = frame.bridge.xy;
    let tangent = abs(axis.yx);
    let width = frame.bridge.w;
    let x = dot(quad.position.xy, tangent) - frame.bridge.z;
    let y = dot(quad.local, axis) - dot(quad.half_size, abs(axis));
    let depth = frame.landing.x;
    let progress = frame.landing.w;
    let scale = frame.base.z;
    var distance = edge;
    var own = 1.0;
    if abs(x) <= width && y > -width {
        if frame.landing.z < 0.0 {
            let pull = smoothstep(0.40, 0.88, progress);
            let size = min(width * 0.48, depth * 0.46);
            let nose = min(size * 0.26, 3.0 * scale);
            let start = vec2<f32>(0.0, -size * 0.46);
            let end = vec2<f32>(clamp(frame.landing.y, nose - width, width - nose), depth - nose);
            let line = end - start;
            let delta = vec2<f32>(x, y) - start;
            let t = clamp(dot(delta, line) / max(dot(line, line), 0.001), 0.0, 1.0 - pull);
            let radius = mix(size, nose, t * (2.0 - t)) * (1.0 - pull);
            distance = fuse(edge, length(delta - line * t) - radius, size * 0.86 * (1.0 - pull));
        } else {
            let pinch = smoothstep(0.16, 0.86, progress);
            let joint = min(width * 0.28, depth * 0.48);
            let bend = min(width * 0.12, depth * 0.28);
            let t = clamp(y / depth, 0.0, 1.0);
            let v = 2.0 * t - 1.0;
            let full = width * 0.42;
            let flat = max(0.0, frame.landing.z - frame.base.x * 0.6);
            let foot = min(full, flat);
            let slack = flat - foot;
            let shift = frame.landing.y - clamp(frame.landing.y, -slack, slack);
            let swing = t * t * (3.0 - 2.0 * t);
            let turn = 6.0 * t * (1.0 - t) / depth;
            let off = x - shift * swing;
            let slope = (full - foot - sign(off) * shift) * turn - 4.0 * bend * v / depth;
            let neck = mix(full, -joint, pinch) - bend * (1.0 - v * v) - (full - foot) * swing;
            let stem = (abs(off) - neck) * inverseSqrt(1.0 + slope * slope);
            let anchor = vec2<f32>(x - frame.landing.y, y - depth - frame.base.y);
            let base = squircle_distance_fast(anchor, vec2<f32>(frame.landing.z, frame.base.y), quad.squircles.zw);
            distance = fuse(edge, fuse(stem, base, joint), joint);
            own = clamp((base - distance) / scale, 0.0, 1.0) * clamp(base / scale + 2.0, 0.0, 1.0);
        }
    }
    let coverage = clamp(0.5 - distance, 0.0, 1.0);
    let fill = clamp(0.5 - distance - border, 0.0, 1.0);
    return (quad.color * fill + quad.border_color * (coverage - fill)) * own;
}

@fragment
fn fs_main(quad: QuadOut) -> @location(0) vec4<f32> {
    let radius = quad.shape.x;
    let border = quad.shape.y;
    if radius < 0.0 {
        let edge = squircle_distance_fast(quad.local, quad.half_size, quad.squircles.xy);
        return joined_panel(quad, edge, border);
    }
    if border < 0.0 {
        let blur = -border;
        let distance = squircle_distance_fast(quad.local, quad.half_size - blur, quad.squircles.xy);
        return quad.color * (1.0 - smoothstep(-blur, blur, distance)) * clip_coverage_fast(quad.position.xy, quad.clip_params);
    }
    let coverage = clamp(0.5 - squircle_distance_fast(quad.local, quad.half_size, quad.squircles.xy), 0.0, 1.0);
    var fill = coverage;
    if border > 0.0 {
        let inner = squircle_distance_fast(quad.local, quad.half_size - border, quad.squircles.zw);
        fill = min(coverage, clamp(0.5 - inner, 0.0, 1.0));
    }
    let color = quad.color * quad.strength * quad.strength;
    return (color * fill + quad.border_color * (coverage - fill)) * clip_coverage_fast(quad.position.xy, quad.clip_params);
}
