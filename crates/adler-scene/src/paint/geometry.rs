use crate::{Region, Shadow};

pub(super) fn reach(shadow: &Shadow) -> f32 {
    shadow.blur + shadow.spread
}

pub(super) fn spread_of(shadow: &Shadow) -> f32 {
    reach(shadow) + shadow.x.abs().max(shadow.y.abs())
}

pub(super) fn area(region: Region) -> [i32; 4] {
    [
        region.x0,
        region.y0,
        region.x1 - region.x0,
        region.y1 - region.y0,
    ]
}

pub(crate) fn grown([x, y, width, height]: [f32; 4], by: f32, shift: (f32, f32)) -> [f32; 4] {
    [
        x + shift.0 - by,
        y + shift.1 - by,
        width + 2.0 * by,
        height + 2.0 * by,
    ]
}

pub(crate) fn pixels([x, y, width, height]: [f32; 4], scale: f32) -> [f32; 4] {
    let left = (x * scale).round();
    let top = (y * scale).round();
    let right = ((x + width) * scale).round();
    let bottom = ((y + height) * scale).round();
    [left, top, right - left, bottom - top]
}
