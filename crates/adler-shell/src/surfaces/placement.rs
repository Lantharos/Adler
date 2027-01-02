use adler_scene::{Align, PopupPlacement, Side};
use adler_wayland::{Direction, PopupPosition};

pub(crate) fn position(
    rect: [f32; 4],
    size: (f32, f32),
    placement: PopupPlacement,
) -> PopupPosition {
    let [mut x, mut y, mut width, mut height] = rect;
    if placement.from_center {
        match placement.side {
            Side::Top | Side::Bottom => {
                x += width / 2.0;
                width = 1.0;
            }
            Side::Left | Side::Right => {
                y += height / 2.0;
                height = 1.0;
            }
        }
    }
    let (anchor, gravity) = if placement.centered {
        (Direction::Center, Direction::Center)
    } else {
        directions(placement.side, placement.align)
    };
    let gap = if placement.fluid.is_some() && placement.point_anchor(rect) {
        placement.gap.min(0.0)
    } else if placement.fluid.is_some() {
        placement.gap.min(0.0) - placement.overlap
    } else {
        placement.gap
    }
    .round() as i32;
    let shift = placement.shift.round() as i32;
    let vertical = matches!(placement.side, Side::Top | Side::Bottom);
    let gap = if !vertical && gap > 0 && width > 1.0 {
        x -= gap as f32;
        width += 2.0 * gap as f32;
        0
    } else {
        gap
    };
    PopupPosition {
        anchor_rect: [x, y, width, height].map(|value| value.round() as i32),
        size: (size.0.ceil() as u32, size.1.ceil() as u32),
        margin: placement.margin,
        anchor,
        gravity,
        vertical,
        offset: match placement.side {
            Side::Top => (shift, -gap),
            Side::Bottom => (shift, gap),
            Side::Left => (-gap, shift),
            Side::Right => (gap, shift),
        },
    }
}

fn directions(side: Side, align: Align) -> (Direction, Direction) {
    use Direction::*;
    match (side, align) {
        (Side::Top, Align::Start) => (TopLeft, TopRight),
        (Side::Top, Align::Center) => (Top, Top),
        (Side::Top, Align::End) => (TopRight, TopLeft),
        (Side::Bottom, Align::Start) => (BottomLeft, BottomRight),
        (Side::Bottom, Align::Center) => (Bottom, Bottom),
        (Side::Bottom, Align::End) => (BottomRight, BottomLeft),
        (Side::Left, Align::Start) => (TopLeft, BottomLeft),
        (Side::Left, Align::Center) => (Left, Left),
        (Side::Left, Align::End) => (BottomLeft, TopLeft),
        (Side::Right, Align::Start) => (TopRight, BottomRight),
        (Side::Right, Align::Center) => (Right, Right),
        (Side::Right, Align::End) => (BottomRight, TopRight),
    }
}
