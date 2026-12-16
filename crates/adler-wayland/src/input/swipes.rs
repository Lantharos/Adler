use std::collections::HashMap;

use kestrel_protocols::swipes::client::{
    kestrel_swipe_manager_v1::{Axis, KestrelSwipeManagerV1},
    kestrel_swipe_v1::{self, KestrelSwipeV1},
};
use wayland_client::{Connection, Dispatch, QueueHandle, delegate_noop};

use crate::state::State;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SwipePhase {
    Begin,
    Update(f32),
    End { progress: f32, velocity: f32 },
    Cancel,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SwipeEvent {
    pub id: u32,
    pub phase: SwipePhase,
}

pub(crate) struct Swipes {
    manager: KestrelSwipeManagerV1,
    held: HashMap<u32, KestrelSwipeV1>,
}

impl Swipes {
    pub(crate) fn new(manager: KestrelSwipeManagerV1) -> Self {
        Self {
            manager,
            held: HashMap::new(),
        }
    }

    pub(crate) fn hold(&mut self, id: u32, fingers: u32, vertical: bool, qh: &QueueHandle<State>) {
        let axis = if vertical {
            Axis::Vertical
        } else {
            Axis::Horizontal
        };
        let swipe = self.manager.get_swipe(fingers, axis, qh, id);
        if let Some(replaced) = self.held.insert(id, swipe) {
            replaced.destroy();
        }
    }

    pub(crate) fn release(&mut self, id: u32) {
        if let Some(swipe) = self.held.remove(&id) {
            swipe.destroy();
        }
    }
}

impl Dispatch<KestrelSwipeV1, u32> for State {
    fn event(
        state: &mut Self,
        _: &KestrelSwipeV1,
        event: kestrel_swipe_v1::Event,
        id: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let phase = match event {
            kestrel_swipe_v1::Event::Begin { .. } => SwipePhase::Begin,
            kestrel_swipe_v1::Event::Update { progress, .. } => SwipePhase::Update(progress as f32),
            kestrel_swipe_v1::Event::End {
                progress, velocity, ..
            } => SwipePhase::End {
                progress: progress as f32,
                velocity: velocity as f32,
            },
            kestrel_swipe_v1::Event::Cancel { .. } => SwipePhase::Cancel,
            _ => return,
        };
        state.changes.swipes.push(SwipeEvent { id: *id, phase });
    }
}

delegate_noop!(State: KestrelSwipeManagerV1);
