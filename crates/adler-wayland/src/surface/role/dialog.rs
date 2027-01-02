use wayland_client::{
    Connection, Dispatch, QueueHandle, delegate_noop, globals::GlobalList,
    protocol::wl_surface::WlSurface,
};
use wayland_protocols::xdg::{
    dialog::v1::client::{xdg_dialog_v1::XdgDialogV1, xdg_wm_dialog_v1::XdgWmDialogV1},
    foreign::zv2::client::{
        zxdg_exported_v2::{self, ZxdgExportedV2},
        zxdg_exporter_v2::ZxdgExporterV2,
        zxdg_imported_v2::ZxdgImportedV2,
        zxdg_importer_v2::ZxdgImporterV2,
    },
    shell::client::xdg_toplevel::XdgToplevel,
};

use crate::state::State;

pub(crate) fn export(
    surface: &WlSurface,
    globals: &GlobalList,
    qh: &QueueHandle<State>,
) -> Option<ZxdgExportedV2> {
    let exporter = globals.bind::<ZxdgExporterV2, _, _>(qh, 1..=1, ()).ok()?;
    let exported = exporter.export_toplevel(surface, qh, ());
    exporter.destroy();
    Some(exported)
}

impl Dispatch<ZxdgExportedV2, ()> for State {
    fn event(
        state: &mut Self,
        _: &ZxdgExportedV2,
        event: zxdg_exported_v2::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zxdg_exported_v2::Event::Handle { handle } = event {
            state.portal_parent = Some(format!("wayland:{handle}"));
            state.changes.exported = true;
        }
    }
}

pub(crate) fn attach(
    parent: &str,
    surface: &WlSurface,
    toplevel: &XdgToplevel,
    globals: &GlobalList,
    qh: &QueueHandle<State>,
) {
    let Some(handle) = parent.strip_prefix("wayland:").filter(|s| !s.is_empty()) else {
        return;
    };
    let Ok(importer) = globals.bind::<ZxdgImporterV2, _, _>(qh, 1..=1, ()) else {
        return;
    };
    let imported = importer.import_toplevel(handle.to_owned(), qh, ());
    importer.destroy();
    imported.set_parent_of(surface);
    if let Ok(manager) = globals.bind::<XdgWmDialogV1, _, _>(qh, 1..=1, ()) {
        let dialog = manager.get_xdg_dialog(toplevel, qh, ());
        manager.destroy();
        dialog.set_modal();
    }
}

delegate_noop!(State: ZxdgExporterV2);
delegate_noop!(State: ZxdgImporterV2);
delegate_noop!(State: ignore ZxdgImportedV2);
delegate_noop!(State: XdgWmDialogV1);
delegate_noop!(State: XdgDialogV1);
