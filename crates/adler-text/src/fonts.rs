use std::cell::{LazyCell, RefCell, RefMut};
use std::rc::Rc;

use crate::TextSystem;

type Finding = Box<dyn FnOnce() -> RefCell<TextSystem>>;

/// The system's fonts, found on a thread of their own from when they are asked for until they are first used.
#[derive(Clone)]
pub struct Fonts(Rc<LazyCell<RefCell<TextSystem>, Finding>>);

impl Fonts {
    pub fn find() -> Self {
        let finding = std::thread::spawn(TextSystem::default);
        Self(Rc::new(LazyCell::new(Box::new(move || {
            RefCell::new(finding.join().expect("finding fonts doesn't panic"))
        }))))
    }

    pub fn borrow_mut(&self) -> RefMut<'_, TextSystem> {
        self.0.borrow_mut()
    }
}
