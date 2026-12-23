use wayland_client::{Connection, Dispatch, QueueHandle, delegate_noop};
use wayland_protocols::xdg::shell::client::{xdg_popup, xdg_positioner, xdg_surface, xdg_wm_base};

use crate::state::State;
use crate::surface::pane::SurfaceId;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Direction {
    #[default]
    Center,
    Top,
    Bottom,
    Left,
    Right,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PopupPosition {
    pub anchor_rect: [i32; 4],
    pub size: (u32, u32),
    pub anchor: Direction,
    pub gravity: Direction,
    pub offset: (i32, i32),
    pub vertical: bool,
}

pub(crate) struct PopupObjects {
    pub(crate) xdg_surface: xdg_surface::XdgSurface,
    pub(crate) popup: xdg_popup::XdgPopup,
    repositions: u32,
}

impl PopupObjects {
    pub(crate) fn new(xdg_surface: xdg_surface::XdgSurface, popup: xdg_popup::XdgPopup) -> Self {
        Self {
            xdg_surface,
            popup,
            repositions: 0,
        }
    }

    pub(crate) fn reposition(
        &mut self,
        wm_base: &xdg_wm_base::XdgWmBase,
        position: PopupPosition,
        qh: &QueueHandle<State>,
    ) {
        let positioner = positioner(wm_base, position, qh);
        self.repositions += 1;
        self.popup.reposition(&positioner, self.repositions);
        positioner.destroy();
    }

    pub(crate) fn destroy(self) {
        self.popup.destroy();
        self.xdg_surface.destroy();
    }
}

pub(crate) fn positioner(
    wm_base: &xdg_wm_base::XdgWmBase,
    position: PopupPosition,
    qh: &QueueHandle<State>,
) -> xdg_positioner::XdgPositioner {
    use xdg_positioner::ConstraintAdjustment;
    let positioner = wm_base.create_positioner(qh, ());
    let [x, y, width, height] = position.anchor_rect;
    positioner.set_anchor_rect(x, y, width.max(1), height.max(1));
    positioner.set_size(position.size.0.max(1) as i32, position.size.1.max(1) as i32);
    positioner.set_anchor(anchor(position.anchor));
    positioner.set_gravity(gravity(position.gravity));
    positioner.set_offset(position.offset.0, position.offset.1);
    positioner.set_constraint_adjustment(if width == 1 && height == 1 {
        ConstraintAdjustment::FlipX
            | ConstraintAdjustment::FlipY
            | ConstraintAdjustment::SlideX
            | ConstraintAdjustment::SlideY
    } else if position.vertical {
        ConstraintAdjustment::FlipY | ConstraintAdjustment::SlideX
    } else {
        ConstraintAdjustment::FlipX | ConstraintAdjustment::SlideY
    });
    positioner
}

fn anchor(direction: Direction) -> xdg_positioner::Anchor {
    use xdg_positioner::Anchor;
    match direction {
        Direction::Center => Anchor::None,
        Direction::Top => Anchor::Top,
        Direction::Bottom => Anchor::Bottom,
        Direction::Left => Anchor::Left,
        Direction::Right => Anchor::Right,
        Direction::TopLeft => Anchor::TopLeft,
        Direction::TopRight => Anchor::TopRight,
        Direction::BottomLeft => Anchor::BottomLeft,
        Direction::BottomRight => Anchor::BottomRight,
    }
}

fn gravity(direction: Direction) -> xdg_positioner::Gravity {
    use xdg_positioner::Gravity;
    match direction {
        Direction::Center => Gravity::None,
        Direction::Top => Gravity::Top,
        Direction::Bottom => Gravity::Bottom,
        Direction::Left => Gravity::Left,
        Direction::Right => Gravity::Right,
        Direction::TopLeft => Gravity::TopLeft,
        Direction::TopRight => Gravity::TopRight,
        Direction::BottomLeft => Gravity::BottomLeft,
        Direction::BottomRight => Gravity::BottomRight,
    }
}

impl Dispatch<xdg_popup::XdgPopup, SurfaceId> for State {
    fn event(
        state: &mut Self,
        _: &xdg_popup::XdgPopup,
        event: xdg_popup::Event,
        id: &SurfaceId,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            xdg_popup::Event::Configure {
                x,
                y,
                width,
                height,
            } if width > 0 && height > 0 => {
                if let Some(pane) = state.panes.get_mut(id) {
                    pane.popup_origin = [x, y];
                    pane.pending_size = (width as u32, height as u32);
                }
            }
            xdg_popup::Event::PopupDone => {
                state.input.push(crate::input::InputEvent::PopupDone(*id))
            }
            _ => {}
        }
    }
}

delegate_noop!(State: xdg_positioner::XdgPositioner);
