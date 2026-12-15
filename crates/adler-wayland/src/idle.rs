use std::collections::HashMap;

use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::{Connection, Dispatch, QueueHandle, delegate_noop};
use wayland_protocols::ext::idle_notify::v1::client::{
    ext_idle_notification_v1::{self, ExtIdleNotificationV1},
    ext_idle_notifier_v1::ExtIdleNotifierV1,
};

use crate::state::State;

pub(crate) struct IdleWatches {
    notifier: ExtIdleNotifierV1,
    watching: HashMap<u32, ExtIdleNotificationV1>,
}

impl IdleWatches {
    pub(crate) fn new(notifier: ExtIdleNotifierV1) -> Self {
        Self {
            notifier,
            watching: HashMap::new(),
        }
    }

    pub(crate) fn watch(
        &mut self,
        id: u32,
        milliseconds: u32,
        seat: &WlSeat,
        qh: &QueueHandle<State>,
    ) {
        let notification = self
            .notifier
            .get_idle_notification(milliseconds, seat, qh, id);
        if let Some(replaced) = self.watching.insert(id, notification) {
            replaced.destroy();
        }
    }

    pub(crate) fn unwatch(&mut self, id: u32) {
        if let Some(notification) = self.watching.remove(&id) {
            notification.destroy();
        }
    }
}

impl Dispatch<ExtIdleNotificationV1, u32> for State {
    fn event(
        state: &mut Self,
        _: &ExtIdleNotificationV1,
        event: ext_idle_notification_v1::Event,
        &id: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let idled = match event {
            ext_idle_notification_v1::Event::Idled => true,
            ext_idle_notification_v1::Event::Resumed => false,
            _ => return,
        };
        state.changes.idle.push((id, idled));
    }
}

delegate_noop!(State: ExtIdleNotifierV1);
