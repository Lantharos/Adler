use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Deref;
use std::rc::Rc;

thread_local! {
    static KEPT: RefCell<HashMap<TypeId, Rc<dyn Any>>> = RefCell::default();
}

/// Something the app keeps with [`App::manage`](crate::App::manage). Commands ask for it by taking a
/// `State` of its type.
pub struct State<T>(Rc<T>);

impl<T> Clone for State<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T> Deref for State<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.0
    }
}

pub(crate) fn give<T: 'static>(value: Rc<T>) -> State<T> {
    KEPT.with_borrow_mut(|kept| kept.insert(TypeId::of::<T>(), value.clone()));
    State(value)
}

pub(crate) fn find<T: 'static>() -> Option<State<T>> {
    let value = KEPT.with_borrow(|kept| kept.get(&TypeId::of::<T>()).cloned())?;
    Some(State(value.downcast().expect("kept under its own type")))
}

pub(crate) fn drop_all() {
    let kept = KEPT.take();
    drop(kept);
}
