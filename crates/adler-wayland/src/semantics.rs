use crate::state::State;
use kestrel_protocols::semantics::client::adler_semantics_v1::{self, AdlerSemanticsV1};
use wayland_client::{Connection, Dispatch, QueueHandle};

impl Dispatch<AdlerSemanticsV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &AdlerSemanticsV1,
        event: adler_semantics_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let adler_semantics_v1::Event::Inspect { reply, .. } = event else {
            return;
        };
        state.changes.inspections.push(reply);
    }
}
