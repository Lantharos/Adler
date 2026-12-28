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
    let half_size = quad.rect.zw * 0.5;
    let radius = quad.shape.x;
    let border = quad.shape.y;
    var outer = vec2<f32>(0.0, 2.0);
    var inner = vec2<f32>(0.0, 2.0);
    if radius >= 0.0 {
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
    out.local = (corner - 0.5) * quad.rect.zw;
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

fn glass_fill(quad: QuadOut, edge: f32, near: f32, border: f32) -> vec4<f32> {
    let coverage = smoothstep(-0.5, 0.5, edge);
    let fill = smoothstep(border - 0.5, border + 0.5, edge);
    let rim = smoothstep(0.0, border * 2.5, near);
    return quad.color * fill + quad.border_color * (coverage - fill) * rim;
}

fn droplet(quad: QuadOut, progress: f32, border: f32) -> vec4<f32> {
    let width = quad.half_size.x;
    let height = quad.half_size.y;
    let pinch = smoothstep(0.16, 0.86, progress);
    let join = max(0.01, min(width * 0.28, height * 0.96));
    let bend = min(width * 0.12, height * 0.56);
    let v = quad.local.y / height;
    let slope = 2.0 * bend * v / height;
    let neck = mix(width * 0.42 - bend, -join - bend, pinch);
    let stem = (abs(quad.local.x) - neck - bend * v * v) * inverseSqrt(1.0 + slope * slope);
    let near = height - abs(quad.local.y);
    return glass_fill(quad, -fuse(near, stem, join), near, border);
}

@fragment
fn fs_main(quad: QuadOut) -> @location(0) vec4<f32> {
    let radius = quad.shape.x;
    let border = quad.shape.y;
    if radius < 0.0 {
        return droplet(quad, -radius - 2.0, border);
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
