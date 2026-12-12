struct Frame {
    viewport: vec2<f32>,
    atlas: vec2<f32>,
}

var<immediate> frame: Frame;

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

const CORNER_REACH: f32 = 1.8666667;
const CORNER_CUT: f32 = 0.29289322;

fn turned(rect: vec4<f32>, corner: vec2<f32>, turn: vec2<f32>) -> vec2<f32> {
    let local = (corner - 0.5) * rect.zw;
    let spun = vec2<f32>(turn.x * local.x - turn.y * local.y, turn.y * local.x + turn.x * local.y);
    return rect.xy + rect.zw * 0.5 + spun;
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

fn squircle_distance(p: vec2<f32>, half_size: vec2<f32>, radius: f32) -> f32 {
    let limit = min(half_size.x, half_size.y);
    let reach = min(radius * CORNER_REACH, limit);
    let q = abs(p) - half_size + reach;
    if reach <= 0.0 || q.x <= 0.0 || q.y <= 0.0 {
        let edge = q - reach;
        return max(edge.x, edge.y);
    }
    let circle = min(radius, limit);
    let n = log(0.5) / log(1.0 - CORNER_CUT * circle / reach);
    let o = q / reach;
    let l = pow(pow(o.x, n) + pow(o.y, n), 1.0 / n);
    let slope = pow(o / l, vec2<f32>(n - 1.0));
    return (l - 1.0) * reach / length(slope);
}

@fragment
fn fs_main(quad: QuadOut) -> @location(0) vec4<f32> {
    let radius = quad.shape.x;
    let border = quad.shape.y;
    let coverage = clamp(0.5 - squircle_distance(quad.local, quad.half_size, radius), 0.0, 1.0);
    var fill = coverage;
    if border > 0.0 {
        let inner = squircle_distance(quad.local, quad.half_size - border, max(radius - border, 0.0));
        fill = min(coverage, clamp(0.5 - inner, 0.0, 1.0));
    }
    return quad.color * fill + quad.border_color * (coverage - fill);
}
