use kestrel_protocols::window_preview::client::{
    kestrel_window_preview_manager_v1::KestrelWindowPreviewManagerV1,
    kestrel_window_preview_v1::KestrelWindowPreviewV1,
};
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{QueueHandle, delegate_noop};

use crate::state::State;
use crate::toplevels::Toplevels;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PreviewArea {
    pub toplevel: u32,
    pub rect: [i32; 4],
    pub opacity: f32,
}

struct Shown {
    object: KestrelWindowPreviewV1,
    area: PreviewArea,
}

impl Shown {
    fn new(object: KestrelWindowPreviewV1, area: PreviewArea) -> Self {
        let [x, y, width, height] = area.rect;
        object.set_area(x, y, width, height);
        object.set_opacity(f64::from(area.opacity));
        Self { object, area }
    }

    fn update(&mut self, area: PreviewArea) {
        if area.rect != self.area.rect {
            let [x, y, width, height] = area.rect;
            self.object.set_area(x, y, width, height);
        }
        if area.opacity != self.area.opacity {
            self.object.set_opacity(f64::from(area.opacity));
        }
        self.area = area;
    }
}

#[derive(Default)]
pub(crate) struct Previews(Vec<Shown>);

pub(crate) struct PreviewSources<'a> {
    pub(crate) manager: &'a KestrelWindowPreviewManagerV1,
    pub(crate) toplevels: &'a Toplevels,
    pub(crate) surface: &'a WlSurface,
}

impl Previews {
    pub(crate) fn set(
        &mut self,
        areas: &[PreviewArea],
        sources: PreviewSources<'_>,
        qh: &QueueHandle<State>,
    ) {
        self.0.retain(|shown| {
            let kept = areas
                .iter()
                .any(|area| area.toplevel == shown.area.toplevel);
            if !kept {
                shown.object.destroy();
            }
            kept
        });
        for &area in areas {
            if let Some(shown) = self
                .0
                .iter_mut()
                .find(|shown| shown.area.toplevel == area.toplevel)
            {
                shown.update(area);
            } else if let Some(handle) = sources.toplevels.handle(area.toplevel) {
                let object = sources.manager.get_preview(sources.surface, handle, qh, ());
                self.0.push(Shown::new(object, area));
            }
        }
    }

    pub(crate) fn destroy(self) {
        for shown in self.0 {
            shown.object.destroy();
        }
    }
}

delegate_noop!(State: KestrelWindowPreviewManagerV1);
delegate_noop!(State: KestrelWindowPreviewV1);
