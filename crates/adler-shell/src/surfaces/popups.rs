use adler_scene::{FluidTarget, Node, Popup};
use adler_wayland::SurfaceId;

use super::placement::position;
use crate::Error;
use crate::Event;
use crate::app::App;
use crate::surfaces::{Kind, Shown};

impl App {
    pub(crate) fn popup_over_pointer_layer(&self) -> Option<Popup> {
        let layer = self.scene.pointer_layer()?;
        self.scene.popups().find(|popup| {
            popup.placement.grab
                && popup.placement.fluid != Some(FluidTarget::Closed)
                && !self.dismissed.contains(&popup.root)
                && self.scene.root_of(popup.anchor) == layer
        })
    }

    pub(crate) fn close_menu_over_panel(&mut self, events: &mut Vec<Event>) -> bool {
        let Some(panel) = self.scene.pointer_root() else {
            return false;
        };
        if !self
            .scene
            .popups()
            .any(|popup| popup.root == panel && popup.placement.sheet)
        {
            return false;
        }
        let menu = self.scene.popups().find(|popup| {
            popup.placement.grab
                && !popup.placement.sheet
                && popup.placement.fluid != Some(FluidTarget::Closed)
                && self.scene.root_of(popup.anchor) == panel
        });
        let Some(menu) = menu else {
            return false;
        };
        events.push(Event::Dismissed(menu.root));
        true
    }

    pub(crate) fn close_held_menu(&mut self, events: &mut Vec<Event>) -> bool {
        let menu = self.scene.popups().find(|popup| {
            popup.placement.grab
                && !popup.placement.sheet
                && popup.placement.fluid != Some(FluidTarget::Closed)
                && !self.dismissed.contains(&popup.root)
        });
        let Some(menu) = menu else {
            return false;
        };
        events.push(Event::Dismissed(menu.root));
        true
    }

    pub(crate) fn sync_popups(&mut self) -> Result<(), Error> {
        let popups: Vec<Popup> = self.scene.popups().collect();
        self.dismissed
            .retain(|root| popups.iter().any(|popup| popup.root == *root));
        let mut gone: Vec<SurfaceId> = self
            .surfaces
            .iter()
            .filter(|(_, shown)| {
                shown.kind == Kind::Popup && !popups.iter().any(|popup| popup.root == shown.root)
            })
            .map(|(&id, _)| id)
            .collect();
        gone.sort_unstable_by_key(|id| std::cmp::Reverse(id.0));
        for id in gone {
            self.close_surface(id)?;
        }
        let mut waiting: Vec<Popup> = popups
            .into_iter()
            .filter(|popup| !self.dismissed.contains(&popup.root))
            .collect();
        while !waiting.is_empty() {
            let before = waiting.len();
            let mut remaining = Vec::with_capacity(waiting.len());
            for popup in waiting {
                if !self.place(popup)? {
                    remaining.push(popup);
                }
            }
            waiting = remaining;
            if waiting.len() == before {
                break;
            }
        }
        Ok(())
    }

    pub(crate) fn surface_of(&self, root: Node) -> Option<SurfaceId> {
        self.surfaces
            .iter()
            .find(|(_, shown)| shown.root == root)
            .map(|(&id, _)| id)
    }

    fn place(&mut self, popup: Popup) -> Result<bool, Error> {
        let Some(parent) = self.surface_of(self.scene.root_of(popup.anchor)) else {
            return Ok(false);
        };
        let over = &self.surfaces[&parent];
        if !over.mapped && !(over.kind == Kind::Decoration && over.configured) {
            return Ok(false);
        }
        let open = self.surface_of(popup.root);
        if let Some(id) = open {
            let shown = self.surfaces.get_mut(&id).expect("found above");
            let closing = popup.placement.fluid == Some(FluidTarget::Closed);
            if popup.placement.grab && shown.yields != closing {
                shown.yields = closing;
                self.window.yield_popup(id, closing);
            }
            if shown.frame_pending || !shown.configured {
                return Ok(true);
            }
        }
        self.layout_surface(parent);
        let Some(rect) = self.scene.rect(popup.anchor) else {
            return Ok(false);
        };
        self.scene
            .compute(popup.root, None, &mut self.fonts.borrow_mut());
        match open {
            Some(id) => {
                if self.surfaces[&id].needs_commit && self.scene.resizing(popup.root) {
                    return Ok(true);
                }
                let (width, height) = self.scene.content_size(popup.root);
                let reserved = self
                    .window
                    .physical_of(id, (width.ceil() as u32, height.ceil() as u32));
                self.renderer().reserve(id.0, reserved)?;
                let wanted = position(rect, self.scene.frame_size(popup.root), popup.placement);
                let shown = self.surfaces.get_mut(&id).expect("found above");
                if shown.position != Some(wanted) {
                    shown.position = Some(wanted);
                    shown.configured = false;
                    self.window.move_popup(id, wanted);
                }
            }
            None => {
                let wanted = position(rect, self.scene.frame_size(popup.root), popup.placement);
                let id = self.window.open_popup(
                    parent,
                    wanted,
                    popup.placement.grab,
                    popup.placement.parent_press,
                )?;
                let size = self.window.physical_size(id);
                self.renderer().add_surface(id.0, size);
                if popup.placement.fluid.is_some() {
                    self.scene.anchor_popup(popup.root, popup.anchor, rect);
                }
                self.surfaces.insert(id, Shown::popup(popup.root, wanted));
            }
        }
        Ok(true)
    }
}
