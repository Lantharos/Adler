use adler_script::{ScreenOutput, Script, Toplevel};
use adler_wayland::Window;

use crate::{App, Error};

pub(super) fn relist(
    app: &App,
    script: &mut Script,
    last_launching: &mut Option<Vec<String>>,
) -> Result<(), Error> {
    script.toplevels(&toplevels(app.window().toplevels()))?;
    let launching = app.window().launching();
    if last_launching.as_deref() != Some(launching.as_slice()) {
        script.launching(&launching)?;
        *last_launching = Some(launching);
    }
    Ok(())
}

fn toplevels<'a>(listed: impl Iterator<Item = &'a adler_wayland::Toplevel>) -> Vec<Toplevel<'a>> {
    listed
        .map(|toplevel| Toplevel {
            id: toplevel.id,
            identifier: &toplevel.identifier,
            title: &toplevel.title,
            app_id: &toplevel.app_id,
            activated: toplevel.state.activated,
            minimized: toplevel.state.minimized,
            decorated: toplevel.state.decorated,
            maximized: toplevel.state.maximized,
            always_on_top: toplevel.state.always_on_top,
            urgent: toplevel.state.urgent,
            x11: toplevel.state.x11,
            enlarged: toplevel.state.enlarged,
            output: toplevel.output,
            fullscreen: toplevel.state.fullscreen,
            game: toplevel.state.game,
            not_responding: toplevel.state.not_responding,
            sticky: toplevel.state.sticky,
            workspace: toplevel.workspace,
            displays: toplevel.displays,
            work_area: toplevel.work_area,
            tileable: toplevel.tileable,
            interaction: toplevel.interaction,
            icon_name: toplevel.icon.name.as_deref(),
            icon_pixels: toplevel
                .icon
                .images
                .iter()
                .max_by_key(|image| image.size)
                .map(|image| (image.size, &image.pixels)),
            place: toplevel.place.map(|place| (place.output, place.rect)),
            pid: toplevel.pid,
        })
        .collect()
}

pub(super) fn outputs(window: &Window) -> Vec<ScreenOutput> {
    window
        .outputs()
        .into_iter()
        .map(|output| ScreenOutput {
            id: output.id,
            name: output.name,
            description: output.description,
            size: output.size,
            origin: output.origin,
            main: output.main,
        })
        .collect()
}
