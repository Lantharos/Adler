use kestrel_protocols::motion::client::kestrel_motion_v1::{self, KestrelMotionV1};
use wayland_client::{Connection, Dispatch, QueueHandle, WEnum};

use crate::state::State;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Motion {
    #[default]
    Full,
    Reduced,
    Off,
}

impl Dispatch<KestrelMotionV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &KestrelMotionV1,
        event: kestrel_motion_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let kestrel_motion_v1::Event::Motion { motion } = event else {
            return;
        };
        state.motion = match motion {
            WEnum::Value(kestrel_motion_v1::Motion::Reduced) => Motion::Reduced,
            WEnum::Value(kestrel_motion_v1::Motion::Off) => Motion::Off,
            _ => Motion::Full,
        };
        state.changes.motion = true;
    }
}
