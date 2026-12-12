use std::os::fd::BorrowedFd;

pub struct Update {
    pub topic: &'static str,
    pub json: String,
}

pub trait Feed {
    fn fd(&self) -> Option<BorrowedFd<'_>>;
    fn read(&mut self) -> Vec<Update>;
}
