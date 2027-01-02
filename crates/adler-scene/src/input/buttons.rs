use taffy::NodeId;

use crate::{Listen, Node, PointerEvent, Scene};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    Middle,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerAction {
    Moved,
    Pressed(Button),
    Released(Button),
    Cancelled,
}

/// A view that takes the mouse for itself, until every button pressed on it is up again.
pub(crate) struct Grab {
    pub(crate) node: NodeId,
    held: Vec<Button>,
}

impl Scene {
    /// Presses a button, if what is under the pointer takes the mouse for itself.
    pub fn grab_button(&mut self, button: Button) -> Option<PointerEvent> {
        let node = match &self.pointer.grab {
            Some(grab) => grab.node,
            None => self.lineage(self.pointer.hovered).into_iter().find(|&id| {
                [Listen::Pointer, Listen::Click, Listen::Drag, Listen::Menu]
                    .iter()
                    .any(|&listen| self.listens(id, listen))
            })?,
        };
        if !self.listens(node, Listen::Pointer) {
            return None;
        }
        let at = self.local(node)?;
        let grab = self.pointer.grab.get_or_insert(Grab {
            node,
            held: Vec::new(),
        });
        grab.held.push(button);
        Some(PointerEvent::Pointer(
            Node(node),
            PointerAction::Pressed(button),
            at,
        ))
    }

    /// Lets go of a button that was pressed on a view that takes the mouse for itself.
    pub fn release_button(&mut self, button: Button) -> Option<PointerEvent> {
        let grab = self.pointer.grab.as_mut()?;
        let index = grab.held.iter().position(|&held| held == button)?;
        grab.held.remove(index);
        let node = grab.node;
        if grab.held.is_empty() {
            self.pointer.grab = None;
        }
        Some(PointerEvent::Pointer(
            Node(node),
            PointerAction::Released(button),
            self.local(node)?,
        ))
    }

    pub(crate) fn pointer_over(&self) -> Option<PointerEvent> {
        let node = match &self.pointer.grab {
            Some(grab) => grab.node,
            None => self.listener(Listen::Pointer)?,
        };
        let at = self.local(node)?;
        Some(PointerEvent::Pointer(Node(node), PointerAction::Moved, at))
    }

    /// Takes the mouse from the view that has it for itself.
    pub fn cancel_grab(&mut self) -> Option<PointerEvent> {
        let node = Node(self.pointer.grab.take()?.node);
        Some(PointerEvent::Pointer(
            node,
            PointerAction::Cancelled,
            [0.0; 2],
        ))
    }
}
