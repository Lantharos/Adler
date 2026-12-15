use kestrel_protocols::alert_shell::client::{
    kestrel_alert_sheet_manager_v1::KestrelAlertSheetManagerV1,
    kestrel_alert_sheet_v1::{self, KestrelAlertSheetV1},
};
use wayland_client::{Connection, Dispatch, QueueHandle, delegate_noop};

use crate::state::State;
use crate::surface::pane::SurfaceId;

impl Dispatch<KestrelAlertSheetV1, SurfaceId> for State {
    fn event(
        state: &mut Self,
        sheet: &KestrelAlertSheetV1,
        event: kestrel_alert_sheet_v1::Event,
        id: &SurfaceId,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let kestrel_alert_sheet_v1::Event::Configure {
            serial,
            width,
            height,
        } = event
        {
            sheet.ack_configure(serial);
            if let Some(pane) = state.panes.get_mut(id) {
                pane.settle((width, height), &mut state.changes, *id);
            }
        }
    }
}

delegate_noop!(State: KestrelAlertSheetManagerV1);
