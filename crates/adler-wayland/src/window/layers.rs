use crate::state::PaneState;
use crate::surface::glass::GlassRole;
use crate::surface::pane::{Pane, SurfaceId};
use crate::surface::role::layer::{AskedSize, OwnLayer, layer_surface, take_keyboard};
use crate::surface::role::{Edges, KeyboardMode, Layer, LayerOptions, Placement};
use crate::window::Window;

impl Window {
    pub fn open_layer(
        &mut self,
        output: Option<u32>,
        layer: Layer,
        anchor: Edges,
        placement: Placement,
        input: Option<[i32; 4]>,
        keyboard: KeyboardMode,
    ) -> Option<SurfaceId> {
        let (shell, namespace) = self.role.layer_shell()?;
        let shell = shell.clone();
        let namespace = namespace.to_owned();
        let output = match output {
            Some(name) => Some(self.state.outputs.find(name)?.object.clone()),
            None => None,
        };
        let qh = self.queue.handle();
        let id = SurfaceId(self.next_id);
        self.next_id += 1;
        let mut pane = Pane::new(&self.globals, id, GlassRole::Transient, &qh);
        let options = LayerOptions {
            layer,
            namespace,
            anchor,
            exclusive_zone: placement.exclusive_zone,
            keyboard,
            glass: GlassRole::Transient,
        };
        let surface = layer_surface(
            &shell,
            &pane.surface,
            output.as_ref(),
            &options,
            placement,
            id,
            &qh,
        );
        let layer = OwnLayer {
            surface,
            anchor,
            placement,
            input: None,
            keyboard,
        };
        pane.layer = Some(layer);
        self.take_input(&mut pane, input);
        pane.surface.commit();
        self.state.panes.insert(id, PaneState::new((0, 0)));
        self.state.surface_ids.insert(pane.object(), id);
        self.panes.insert(id, pane);
        Some(id)
    }

    pub fn place_note(&self, id: SurfaceId, note: u32) {
        if let Some(workspaces) = &self.state.workspaces {
            workspaces
                .manager
                .place_note(&self.panes[&id].surface, note);
        }
    }

    pub fn move_layer(
        &mut self,
        id: SurfaceId,
        placement: Placement,
        input: Option<[i32; 4]>,
        keyboard: KeyboardMode,
    ) {
        let Some(mut pane) = self.panes.remove(&id) else {
            return;
        };
        let moved = pane
            .layer
            .as_mut()
            .filter(|layer| layer.placement != placement)
            .map(|layer| layer.place(placement));
        let state = self.state.panes.get_mut(&id).expect("an open surface");
        if let Some(Some(asked)) = moved
            && state.presented
        {
            pane.surface
                .frame(&self.queue.handle(), AskedSize(id, asked));
            state.asked = Some(asked);
        }
        let typed = pane
            .layer
            .as_mut()
            .filter(|layer| layer.keyboard != keyboard)
            .map(|layer| {
                layer.keyboard = keyboard;
                take_keyboard(&layer.surface, keyboard);
            })
            .is_some();
        if self.take_input(&mut pane, input) || moved.is_some() || typed {
            pane.commit();
        }
        self.panes.insert(id, pane);
    }

    pub fn show_layer(&mut self, placement: Placement) {
        let surfaces = self.panes.values().filter_map(|pane| pane.role.as_ref());
        self.role.resize_layers(placement, surfaces);
        for pane in self.panes.values().filter(|pane| pane.is_role_layer()) {
            pane.commit();
        }
    }

    pub fn hide_layer(&mut self) {
        for (id, pane) in self.panes.iter().filter(|(_, pane)| pane.is_role_layer()) {
            pane.surface.attach(None, 0, 0);
            pane.commit();
            if let Some(shown) = self.state.panes.get_mut(id) {
                shown.size = (0, 0);
            }
        }
    }

    fn take_input(&self, pane: &mut Pane, input: Option<[i32; 4]>) -> bool {
        let Some(layer) = pane.layer.as_mut().filter(|layer| layer.input != input) else {
            return false;
        };
        layer.input = input;
        match input {
            Some(area) => self.set_input(&pane.surface, area),
            None => pane.surface.set_input_region(None),
        }
        true
    }
}
