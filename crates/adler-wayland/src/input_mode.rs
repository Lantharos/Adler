use kestrel_protocols::input_mode::client::{
    kestrel_input_mode_manager_v1::KestrelInputModeManagerV1,
    kestrel_input_mode_v1::{self, KestrelInputModeV1},
};
use wayland_client::{Connection, Dispatch, QueueHandle, delegate_noop};

use crate::state::State;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InputMode {
    pub touch: bool,
    pub tablet: bool,
    pub keyboard: bool,
    pub pen: bool,
}

impl Dispatch<KestrelInputModeV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &KestrelInputModeV1,
        event: kestrel_input_mode_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let mut mode = state.input_mode;
        match event {
            kestrel_input_mode_v1::Event::Touch { touch } => mode.touch = touch != 0,
            kestrel_input_mode_v1::Event::TabletMode { tablet } => mode.tablet = tablet != 0,
            kestrel_input_mode_v1::Event::Keyboard { attached } => mode.keyboard = attached != 0,
            kestrel_input_mode_v1::Event::Pen { pen } => mode.pen = pen != 0,
            _ => return,
        }
        if mode != state.input_mode {
            state.input_mode = mode;
            state.changes.input_mode = true;
        }
    }
}

delegate_noop!(State: KestrelInputModeManagerV1);
