mod affine;
mod animated;
mod fade;
mod fluid;
mod frames;
mod jump;
mod morph;
mod pose;
mod resize;
mod spring;

use std::collections::hash_map::Entry;
use std::time::{Duration, Instant};

use foldhash::HashMap;
use taffy::NodeId;

use crate::graph::Slide;
use crate::{Color, GraphView};

pub(crate) use affine::{Affine, bounds};
use animated::Animated;
pub(crate) use animated::Phase;
use fade::Fade;
pub(crate) use fluid::{DropFrame, Fluid};
pub use jump::Jump;
use jump::Jumping;
use morph::Morph;
pub use morph::MorphEdge;
pub(crate) use pose::Pose;
pub(crate) use resize::Resize;
pub use spring::Spring;

#[derive(Clone, Debug, PartialEq)]
pub struct Motion {
    pub origin: [f32; 2],
    pub delay: Duration,
    pub settle: Spring,
    pub transition_key: u32,
    pub layout_id: Option<String>,
    pub morph: Option<MorphEdge>,
    pub jump: Option<Jump>,
}

impl Default for Motion {
    fn default() -> Self {
        Self {
            origin: [0.5, 0.5],
            delay: Duration::ZERO,
            settle: Spring::SNAPPY,
            transition_key: 0,
            layout_id: None,
            morph: None,
            jump: None,
        }
    }
}

/// Where a shared element stands: in the window, and within the node that holds it.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Spot {
    pub(crate) holder: NodeId,
    pub(crate) within: (f32, f32),
    pub(crate) position: (f32, f32),
}

impl Spot {
    fn carried_from(self, before: Self) -> bool {
        self.holder == before.holder && self.within == before.within
    }
}

struct Place {
    spot: Spot,
    slide: Animated,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Tint {
    Background,
    Border,
    Image,
}

pub(crate) struct Motions {
    nodes: HashMap<NodeId, Animated>,
    fades: HashMap<(NodeId, Tint), Fade>,
    places: HashMap<String, Place>,
    pub(crate) lifted: Option<NodeId>,
    morphs: HashMap<String, Morph>,
    jumps: HashMap<String, Jumping>,
    graphs: HashMap<NodeId, Slide>,
    generation: u64,
    now: Instant,
    still: bool,
}

impl Default for Motions {
    fn default() -> Self {
        Self {
            nodes: HashMap::default(),
            fades: HashMap::default(),
            places: HashMap::default(),
            lifted: None,
            morphs: HashMap::default(),
            jumps: HashMap::default(),
            graphs: HashMap::default(),
            generation: 0,
            now: Instant::now(),
            still: false,
        }
    }
}

impl Motions {
    pub(crate) fn begin(&mut self, still: bool) {
        self.generation += 1;
        self.now = Instant::now();
        self.still = still;
    }

    pub(crate) fn restart(&mut self, id: NodeId, from: Pose) {
        self.nodes.insert(id, Animated::at(from, Phase::Rest));
    }

    pub(crate) fn node(
        &mut self,
        id: NodeId,
        target: Pose,
        phase: Phase,
        start: Option<Pose>,
        motion: &Motion,
    ) -> Pose {
        let animated = match self.nodes.entry(id) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => {
                let from = start.unwrap_or(target);
                if from == Pose::REST && target == Pose::REST {
                    return Pose::REST;
                }
                let settled = if start.is_some() { Phase::Rest } else { phase };
                entry.insert(Animated::at(from, settled))
            }
        };
        if self.still {
            *animated = Animated::at(target, phase);
            animated.seen = self.generation;
            return target;
        }
        animated.seen = self.generation;
        if motion.settle == Spring::FOLLOW {
            animated.follow_position(target);
        }
        let (spring, delay) = match (animated.phase, phase) {
            (_, Phase::Pressed) => (Spring::PRESS, Duration::ZERO),
            (Phase::Pressed, _) => (Spring::RELEASE, motion.delay),
            (_, Phase::Rest) => (motion.settle, motion.delay),
            _ => (Spring::SNAPPY, motion.delay),
        };
        animated.phase = phase;
        animated.aim(target, spring, delay, self.now);
        animated.advance(self.now)
    }

    pub(crate) fn fade(&mut self, id: NodeId, tint: Tint, target: Color) -> Color {
        if self.still {
            return target;
        }
        let now = self.now;
        let fade = self
            .fades
            .entry((id, tint))
            .or_insert_with(|| Fade::at(target, now));
        fade.seen = self.generation;
        fade.aim(target, now);
        fade.value(now)
    }

    pub(crate) fn place(
        &mut self,
        key: &str,
        spot: Spot,
        nudged: (f32, f32),
        follow: bool,
        fade_in: bool,
    ) -> (Pose, (f32, f32)) {
        let generation = self.generation;
        let now = self.now;
        let place = if let Some(place) = self.places.get_mut(key) {
            place
        } else {
            let from = if fade_in {
                Pose::REST.transparent()
            } else {
                Pose::REST
            };
            let mut slide = Animated::at(from, Phase::Rest);
            slide.aim(Pose::REST, Spring::QUICK, Duration::ZERO, now);
            self.places
                .entry(key.to_owned())
                .or_insert(Place { spot, slide })
        };
        let before = std::mem::replace(&mut place.spot, spot);
        let mut nudge = (0.0, 0.0);
        if self.still || follow {
            place.slide = Animated::at(Pose::REST, Phase::Rest);
        } else if !spot.carried_from(before) {
            nudge = (
                before.position.0 - spot.position.0 - nudged.0,
                before.position.1 - spot.position.1 - nudged.1,
            );
            if nudge != (0.0, 0.0) {
                place.slide.nudge(nudge.0, nudge.1, Spring::SNAPPY, now);
            }
        }
        place.slide.seen = generation;
        (place.slide.advance(now), nudge)
    }

    pub(crate) fn sliding(&self, key: &str) -> bool {
        self.places
            .get(key)
            .is_some_and(|place| place.slide.moving())
    }

    pub(crate) fn morph(
        &mut self,
        key: &str,
        holder: NodeId,
        target: [f32; 5],
        spring: Spring,
    ) -> [f32; 5] {
        if self.still {
            return target;
        }
        let (generation, now) = (self.generation, self.now);
        let morph = if let Some(morph) = self.morphs.get_mut(key) {
            morph
        } else {
            self.morphs
                .entry(key.to_owned())
                .or_insert_with(|| Morph::at(holder, target))
        };
        morph.seen = generation;
        morph.advance(holder, target, spring, now)
    }

    pub(crate) fn jump(&mut self, jump: &Jump) -> [f32; 2] {
        if self.still {
            return [0.0; 2];
        }
        let now = self.now;
        if jump.going && !self.jumps.contains_key(&jump.id) {
            self.jumps.insert(jump.id.clone(), Jumping::from(now));
        }
        let Some(jumping) = self.jumps.get_mut(&jump.id) else {
            return [0.0; 2];
        };
        if !jumping.advance(jump, now) {
            self.jumps.remove(&jump.id);
            return [0.0; 2];
        }
        jumping.seen = self.generation;
        jumping.shown
    }

    /// How many steps a graph is behind its newest value, and the value at its top.
    pub(crate) fn graph(&mut self, id: NodeId, view: &GraphView, reduced: bool) -> (f32, f32) {
        if self.still || reduced || !view.slides {
            return (0.0, view.most);
        }
        let now = self.now;
        let slide = self
            .graphs
            .entry(id)
            .or_insert_with(|| Slide::at(view, now));
        slide.seen = self.generation;
        slide.aim(view, now);
        slide.state(now)
    }

    pub(crate) fn finish(&mut self) {
        let generation = self.generation;
        self.nodes
            .retain(|_, animated| animated.seen == generation && !animated.resting());
        self.fades.retain(|_, fade| fade.seen == generation);
        self.places
            .retain(|_, place| place.slide.seen == generation);
        self.morphs.retain(|_, morph| morph.seen == generation);
        self.jumps.retain(|_, jumping| jumping.seen == generation);
        self.graphs.retain(|_, slide| slide.seen == generation);
    }

    pub(crate) fn moving(&self) -> bool {
        self.nodes.values().any(Animated::moving)
            || self.fades.values().any(|fade| fade.moving(self.now))
            || self.places.values().any(|place| place.slide.moving())
            || self.morphs.values().any(Morph::moving)
            || !self.jumps.is_empty()
            || self.graphs.values().any(|slide| slide.moving(self.now))
    }

    pub(crate) fn shown(&self, id: NodeId, motion: &Motion) -> Pose {
        let pose = self
            .nodes
            .get(&id)
            .map_or(Pose::REST, |animated| animated.shown);
        let jump = motion.jump.as_ref();
        let [x, y] = jump
            .and_then(|jump| self.jumps.get(&jump.id))
            .map_or([0.0; 2], |jumping| jumping.shown);
        let pose = pose.offset(x, y);
        match motion
            .layout_id
            .as_ref()
            .and_then(|key| self.places.get(key))
        {
            Some(place) => {
                let slide = place.slide.shown;
                Pose::new(
                    pose.x() + slide.x(),
                    pose.y() + slide.y(),
                    pose.scale(),
                    pose.rotate(),
                    pose.opacity() * slide.opacity(),
                )
            }
            None => pose,
        }
    }
}
