use kestrel_protocols::color::client::kestrel_color_manager_v1::KestrelColorManagerV1;
use kestrel_protocols::color::client::kestrel_color_output_v1::{self, KestrelColorOutputV1, Mode};
use wayland_client::{Connection, Dispatch, QueueHandle, WEnum, delegate_noop};

use crate::state::State;

pub(super) const DEFAULT: &str = "default";

impl Dispatch<KestrelColorOutputV1, u32> for State {
    fn event(
        state: &mut Self,
        _: &KestrelColorOutputV1,
        event: kestrel_color_output_v1::Event,
        &name: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let kestrel_color_output_v1::Event::Mode {
            mode: WEnum::Value(mode),
        } = event
        else {
            return;
        };
        let color_mode = match mode {
            Mode::Default => DEFAULT,
            _ => return,
        };
        let Some(output) = state
            .outputs
            .list
            .iter_mut()
            .find(|output| output.name == name)
        else {
            return;
        };
        if output.color_mode != color_mode {
            output.color_mode = color_mode;
            state.changes.outputs = true;
        }
    }
}

delegate_noop!(State: ignore KestrelColorManagerV1);
