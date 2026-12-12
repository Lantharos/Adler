use wayland_client::protocol::wl_output;
use wayland_client::{Connection, Dispatch, QueueHandle, WEnum};

use crate::state::State;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Output {
    mode: (i32, i32),
    scale: i32,
    shown: Option<(u32, u32)>,
}

impl Output {
    pub(crate) fn size(&self) -> Option<(u32, u32)> {
        self.shown
    }
}

impl Dispatch<wl_output::WlOutput, ()> for State {
    fn event(
        state: &mut Self,
        _: &wl_output::WlOutput,
        event: wl_output::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let output = &mut state.output;
        match event {
            wl_output::Event::Mode {
                flags: WEnum::Value(flags),
                width,
                height,
                ..
            } if flags.contains(wl_output::Mode::Current) => output.mode = (width, height),
            wl_output::Event::Scale { factor } => output.scale = factor,
            wl_output::Event::Done => {
                let scale = output.scale.max(1);
                let size = Some((
                    (output.mode.0 / scale).max(0) as u32,
                    (output.mode.1 / scale).max(0) as u32,
                ));
                if output.shown != size {
                    output.shown = size;
                    state.changes.screen = true;
                }
            }
            _ => {}
        }
    }
}
