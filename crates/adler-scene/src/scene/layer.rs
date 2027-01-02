use crate::scene::Root;
use crate::{Node, Scene};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Level {
    Background,
    Bottom,
    #[default]
    Top,
    Overlay,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LayerKeyboard {
    #[default]
    None,
    OnDemand,
    Exclusive,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LayerPlacement {
    pub output: Option<u32>,
    pub level: Level,
    pub anchor: [bool; 4],
    pub size: (u32, u32),
    pub exclusive_zone: i32,
    pub margin: [i32; 4],
    pub input: bool,
    pub passive: [i32; 4],
    pub keyboard: LayerKeyboard,
    pub over_lock: bool,
    pub board_note: u32,
}

impl Scene {
    pub fn place_layer(&mut self, node: Node, made: u32, placement: LayerPlacement) {
        self.roots
            .entry(node.0)
            .or_insert_with(|| Root::new(None))
            .layer = Some((made, placement));
    }

    pub fn holds_layer(&self, node: Node) -> bool {
        self.roots
            .get(&node.0)
            .is_some_and(|root| root.layer.is_some())
    }

    pub fn layers(&self) -> Vec<(Node, LayerPlacement)> {
        let mut layers: Vec<_> = self
            .roots
            .iter()
            .filter_map(|(&root, surface)| Some((Node(root), surface.layer?)))
            .collect();
        layers.sort_unstable_by_key(|(_, (made, _))| *made);
        layers
            .into_iter()
            .map(|(root, (_, placement))| (root, placement))
            .collect()
    }
}
