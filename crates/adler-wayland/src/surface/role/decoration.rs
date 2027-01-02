use kestrel_protocols::decoration::client::{
    kestrel_decoration_manager_v1::KestrelDecorationManagerV1,
    kestrel_decoration_v1::{self, KestrelDecorationV1},
};
use wayland_client::{Connection, Dispatch, QueueHandle, delegate_noop};

use crate::input::InputEvent;
use crate::state::State;
use crate::surface::pane::SurfaceId;

impl Dispatch<KestrelDecorationV1, SurfaceId> for State {
    fn event(
        state: &mut Self,
        decoration: &KestrelDecorationV1,
        event: kestrel_decoration_v1::Event,
        id: &SurfaceId,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            kestrel_decoration_v1::Event::Configure {
                serial,
                width,
                height,
                ..
            } => {
                decoration.ack_configure(serial);
                if let Some(pane) = state.panes.get_mut(id)
                    && width > 0
                {
                    pane.settle((width, height), &mut state.changes, *id);
                }
            }
            kestrel_decoration_v1::Event::ShowMenu { x, y } => {
                state.input.push(InputEvent::WindowMenu {
                    surface: *id,
                    x: x as f32,
                    y: y as f32,
                });
            }
            _ => {}
        }
    }
}

delegate_noop!(State: KestrelDecorationManagerV1);
