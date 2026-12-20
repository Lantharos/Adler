use crate::state::State;
#[allow(clippy::single_component_path_imports)]
use wayland_client;
use wayland_client::{Connection, Dispatch, QueueHandle, protocol::*};

pub mod __interfaces {
    use wayland_client::protocol::__interfaces::*;
    wayland_scanner::generate_interfaces!("adler-semantics-v1.xml");
}
use self::__interfaces::*;
wayland_scanner::generate_client_code!("adler-semantics-v1.xml");

impl Dispatch<adler_semantics_v1::AdlerSemanticsV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &adler_semantics_v1::AdlerSemanticsV1,
        event: adler_semantics_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let adler_semantics_v1::Event::Inspect { reply, .. } = event;
        state.changes.inspections.push(reply);
    }
}
