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
    pub clip: Option<[i32; 4]>,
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
        let shown = Self { object, area };
        shown.clip();
        shown
    }

    fn clip(&self) {
        let [x, y, width, height] = self.area.clip.unwrap_or_default();
        self.object.set_clip(x, y, width, height);
    }

    fn update(&mut self, area: PreviewArea) -> bool {
        let changed = area != self.area;
        if area.rect != self.area.rect {
            let [x, y, width, height] = area.rect;
            self.object.set_area(x, y, width, height);
        }
        if area.opacity != self.area.opacity {
            self.object.set_opacity(f64::from(area.opacity));
        }
        let clipped = area.clip != self.area.clip;
        self.area = area;
        if clipped {
            self.clip();
        }
        changed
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
    ) -> bool {
        if self.0.len() == areas.len()
            && self
                .0
                .iter()
                .zip(areas)
                .all(|(shown, area)| shown.area == *area)
        {
            return false;
        }
        let mut sent = false;
        let wanted = |toplevel: u32| {
            areas
                .iter()
                .filter(|area| area.toplevel == toplevel)
                .count()
        };
        let mut seen: Vec<u32> = Vec::new();
        self.0.retain(|shown| {
            let toplevel = shown.area.toplevel;
            let kept = seen.iter().filter(|&&known| known == toplevel).count() < wanted(toplevel);
            seen.push(toplevel);
            if !kept {
                shown.object.destroy();
                sent = true;
            }
            kept
        });
        let mut placed: Vec<u32> = Vec::new();
        for &area in areas {
            let earlier = placed
                .iter()
                .filter(|&&known| known == area.toplevel)
                .count();
            placed.push(area.toplevel);
            if let Some(shown) = self
                .0
                .iter_mut()
                .filter(|shown| shown.area.toplevel == area.toplevel)
                .nth(earlier)
            {
                sent |= shown.update(area);
            } else if let Some(handle) = sources.toplevels.handle(area.toplevel) {
                let object = sources.manager.get_preview(sources.surface, handle, qh, ());
                self.0.push(Shown::new(object, area));
                sent = true;
            }
        }
        sent
    }

    pub(crate) fn destroy(self) {
        for shown in self.0 {
            shown.object.destroy();
        }
    }
}

delegate_noop!(State: KestrelWindowPreviewManagerV1);
delegate_noop!(State: KestrelWindowPreviewV1);
