use std::os::fd::BorrowedFd;

pub struct Update {
    pub topic: &'static str,
    pub json: String,
}

pub trait Feed {
    fn fd(&self) -> Option<BorrowedFd<'_>>;
    fn read(&mut self) -> Vec<Update>;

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
