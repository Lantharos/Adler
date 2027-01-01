use std::os::fd::BorrowedFd;

pub struct Update {
    pub topic: &'static str,
    pub json: String,
}

pub enum Activation {
    Request,
    Token(String),
}

pub trait Feed {
    fn take_activation(&mut self) -> Option<Activation> {
        None
    }

    fn portal_parent(&mut self, _parent: &str) {}

    fn fd(&self) -> Option<BorrowedFd<'_>>;
    fn read(&mut self) -> Vec<Update>;

    fn frames(&mut self) -> Vec<crate::Frame> {
        Vec::new()
    }

    fn grids(&mut self) -> Vec<crate::GridUpdate> {
        Vec::new()
    }

    fn screens(&mut self) -> Vec<crate::ScreenUpdate> {
        Vec::new()
    }

    fn on_screen(&mut self, _screen: u32, _event: crate::ScreenEvent) {}

    fn receive_with_activation(
        &mut self,
        topic: &str,
        json: &str,
        _token: &mut dyn FnMut() -> Option<String>,
    ) -> bool {
        self.receive(topic, json)
    }

    fn receive(&mut self, _topic: &str, _json: &str) -> bool {
        false
    }
}
