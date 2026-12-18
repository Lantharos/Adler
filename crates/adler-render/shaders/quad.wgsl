struct QuadIn {
    @location(0) rect: vec4<f32>,
    @location(1) color: vec4<f32>,
    @location(2) border_color: vec4<f32>,
    @location(3) shape: vec4<f32>,
}

struct QuadOut {
    @builtin(position) position: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) half_size: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) border_color: vec4<f32>,
    @location(4) shape: vec2<f32>,
}

@vertex
fn vs_main(@builtin(vertex_index) index: u32, quad: QuadIn) -> QuadOut {
    let corner = vec2<f32>(f32(index & 1u), f32(index >> 1u));
    let point = turned(quad.rect, corner, quad.shape.zw);
    var out: QuadOut;
    out.position = vec4<f32>(point / frame.viewport * 2.0 - 1.0, 0.0, 1.0);
    out.local = (corner - 0.5) * quad.rect.zw;
    out.half_size = quad.rect.zw * 0.5;
    out.color = quad.color;
    out.border_color = quad.border_color;
    out.shape = quad.shape.xy;
    return out;
}

@fragment
fn fs_main(quad: QuadOut) -> @location(0) vec4<f32> {
    let radius = quad.shape.x;
    let border = quad.shape.y;
    if radius < 0.0 {
        let t = abs(quad.local.y) / quad.half_size.y;
        let width = quad.half_size.x * (1.0 - 0.56 * sqrt(max(0.0, 1.0 - t * t)));
        let edge = width - abs(quad.local.x);
        let coverage = clamp(edge + 0.5, 0.0, 1.0);
        let fill = clamp(edge + 0.5 - border, 0.0, 1.0);
        return quad.color * fill + quad.border_color * (coverage - fill);
    }
    if border < 0.0 {
        let blur = -border;
        let distance = squircle_distance(quad.local, quad.half_size - blur, radius);
        return quad.color * (1.0 - smoothstep(-blur, blur, distance)) * clip_coverage(quad.position.xy);
    }
    let coverage = clamp(0.5 - squircle_distance(quad.local, quad.half_size, radius), 0.0, 1.0);
    var fill = coverage;
    if border > 0.0 {
        let inner = squircle_distance(quad.local, quad.half_size - border, max(radius - border, 0.0));
        fill = min(coverage, clamp(0.5 - inner, 0.0, 1.0));
    }
    return (quad.color * fill + quad.border_color * (coverage - fill)) * clip_coverage(quad.position.xy);
}
