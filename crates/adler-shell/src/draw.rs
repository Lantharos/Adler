use adler_render::{NewTarget, Presentation, Slot};
use adler_wayland::{
    Dmabuf, DropSide, Frame, GlassArea, GlassDrop, GlassLens, GlassScheme, PreviewArea, SurfaceId,
    Window,
};

use crate::Error;
use crate::app::App;

impl App {
    pub(crate) fn draw(&mut self, id: SurfaceId, slot: Slot) -> Result<bool, Error> {
        let root = self.surfaces[&id].root;
        self.layout_surface(id);
        if self.hidden(id) {
            return Ok(false);
        }
        if id == SurfaceId::MAIN
            && let Some(access) = &mut self.access
        {
            access.update(&self.scene, &self.window);
        }
        let list = self.scene.paint(
            root,
            self.window.scale(id),
            &mut self.atlas,
            &mut self.pictures,
        );
        let screens = self.scene.take_drawn_screens();
        self.surfaces
            .get_mut(&id)
            .expect("drawing an open surface")
            .screens = screens;
        if let Some(region) = list.popup_input {
            let shown = self.surfaces.get_mut(&id).expect("drawing an open popup");
            if shown.popup_input != Some(region) {
                self.window.set_popup_input(id, region);
                shown.popup_input = Some(region);
                shown.needs_commit = true;
            }
        }
        let glass: Vec<GlassArea> = list
            .glass
            .iter()
            .map(|area| GlassArea {
                rect: area.rect,
                radius: area.radius,
                shade: area.shade,
                scheme: area.scheme.map(|scheme| match scheme {
                    adler_scene::GlassScheme::Light => GlassScheme::Light,
                    adler_scene::GlassScheme::Dark => GlassScheme::Dark,
                }),
            })
            .collect();
        let lenses: Vec<GlassLens> = list
            .lenses
            .iter()
            .map(|lens| GlassLens {
                rect: lens.rect,
                radius: lens.radius,
                clip: lens.clip,
                strength: lens.strength,
            })
            .collect();
        let drop = list.drop.map(|drop| GlassDrop {
            side: match drop.side {
                adler_scene::Side::Top => DropSide::Top,
                adler_scene::Side::Right => DropSide::Right,
                adler_scene::Side::Bottom => DropSide::Bottom,
                adler_scene::Side::Left => DropSide::Left,
            },
            center: drop.center,
            tip: drop.tip,
            width: drop.width,
            depth: drop.depth,
            progress: drop.progress,
        });
        let glass_changed = self
            .window
            .set_glass(id, &glass, &lenses, drop, list.glass_opacity);
        let previews: Vec<PreviewArea> = list
            .previews
            .iter()
            .map(|area| PreviewArea {
                toplevel: area.toplevel,
                rect: area.rect,
                clip: area.clip,
                opacity: area.opacity,
            })
            .collect();
        if self.window.set_previews(id, &previews) | glass_changed {
            self.surfaces
                .get_mut(&id)
                .expect("drawing an open surface")
                .needs_commit = true;
        }
        let presentation = self
            .renderer
            .as_mut()
            .expect("the window is shown")
            .render(slot, &list, &mut self.atlas, [0.0; 4])?;
        self.release_buffers();
        for target in self.renderer().take_new_targets() {
            share(&mut self.window, target);
        }
        let Some(Presentation {
            target,
            acquire,
            release,
            damage,
            extent,
        }) = presentation
        else {
            return Ok(false);
        };
        let damage: Vec<[i32; 4]> = damage
            .iter()
            .map(|region| {
                [
                    region.x0,
                    region.y0,
                    region.width() as i32,
                    region.height() as i32,
                ]
            })
            .collect();
        let frame = Frame {
            buffer: target,
            acquire,
            release,
            extent,
        };
        self.window.present(id, frame, &damage);
        Ok(true)
    }
}

fn share(window: &mut Window, target: NewTarget) {
    let image = Dmabuf {
        size: target.size,
        fourcc: target.fourcc,
        modifier: target.modifier,
        planes: target
            .planes
            .iter()
            .map(|plane| (plane.offset, plane.stride))
            .collect(),
        fd: target.memory,
    };
    window.add_buffer(target.id, image, target.timeline);
}
