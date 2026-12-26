use kestrel_protocols::activation::client::kestrel_activation_v1::{self, KestrelActivationV1};
use wayland_client::{Connection, Dispatch, QueueHandle, delegate_noop};
use wayland_protocols::xdg::activation::v1::client::{
    xdg_activation_token_v1::{self, XdgActivationTokenV1},
    xdg_activation_v1::XdgActivationV1,
};

use crate::state::State;

pub struct LostApp {
    pub app_id: String,
    pub windows: Option<String>,
}

impl Dispatch<XdgActivationTokenV1, ()> for State {
    fn event(
        state: &mut Self,
        token: &XdgActivationTokenV1,
        event: xdg_activation_token_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_activation_token_v1::Event::Done { token: name } = event {
            state.token = Some(name);
            token.destroy();
        }
    }
}

delegate_noop!(State: XdgActivationV1);

impl Dispatch<KestrelActivationV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &KestrelActivationV1,
        event: kestrel_activation_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            kestrel_activation_v1::Event::Launching { token, app_id } => {
                state.launching.push((token, app_id));
            }
            kestrel_activation_v1::Event::Launched { token } => {
                state.launching.retain(|(known, _)| *known != token);
            }
            kestrel_activation_v1::Event::Reopen { app_id, windows } => {
                state.lost.push(LostApp { app_id, windows });
            }
            _ => return,
        }
        state.changes.toplevels = true;
    }
}
