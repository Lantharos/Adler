use wayland_client::{
    WEnum,
    protocol::wl_pointer::{Axis, Event},
};

use super::InputEvent;

#[derive(Default)]
pub(crate) struct ScrollAxes {
    horizontal: Option<f32>,
    vertical: Option<f32>,
}

impl ScrollAxes {
    fn pending(&mut self, axis: Axis) -> &mut Option<f32> {
        if axis == Axis::HorizontalScroll {
            &mut self.horizontal
        } else {
            &mut self.vertical
        }
    }

    pub(crate) fn event(&mut self, event: Event) -> Option<InputEvent> {
        match event {
            Event::AxisValue120 {
                axis: WEnum::Value(axis),
                value120,
            } => {
                *self.pending(axis) = Some(value120 as f32);
            }
            Event::AxisDiscrete {
                axis: WEnum::Value(axis),
                discrete,
            } => {
                *self.pending(axis) = Some(discrete as f32 * 120.0);
            }
            Event::Axis {
                axis: WEnum::Value(axis),
                value,
                ..
            } => {
                let delta = self.pending(axis).take().unwrap_or(value as f32);
                let (dx, dy) = if axis == Axis::HorizontalScroll {
                    (delta, 0.)
                } else {
                    (0., delta)
                };
                return Some(InputEvent::Scroll { dx, dy });
            }
            Event::Frame => *self = Self::default(),
            _ => {}
        }
        None
    }
}
