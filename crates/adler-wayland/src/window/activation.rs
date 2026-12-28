use super::{SurfaceId, Window};
use crate::activation::LostApp;

impl Window {
    pub fn activate(&mut self, token: Option<String>) {
        if let Some(token) = token {
            if let Some(activation) = &self.activation {
                activation.activate(token, &self.panes[&SurfaceId::MAIN].surface);
            }
        } else {
            self.focus_surface(SurfaceId::MAIN);
        }
    }

    pub fn activation_token(&mut self, app_id: Option<&str>) -> Option<String> {
        let activation = self.activation.as_ref()?;
        let qh = self.queue.handle();
        let token = activation.get_activation_token(&qh, ());
        token.set_serial(self.state.last_serial, &self.globals.seat);
        if let Some(app_id) = app_id {
            token.set_app_id(app_id.to_owned());
        }
        token.commit();
        while self.state.token.is_none() {
            self.queue.blocking_dispatch(&mut self.state).ok()?;
        }
        self.state.token.take()
    }

    pub fn take_lost(&mut self) -> Vec<LostApp> {
        std::mem::take(&mut self.state.lost)
    }

    pub fn launching(&self) -> Vec<String> {
        self.state
            .launching
            .iter()
            .map(|(_, app_id)| app_id.clone())
            .collect()
    }
}
