//! Lines through numbers that keep arriving, such as how busy a processor is.

mod curve;
mod paint;
mod slide;

use crate::{Color, Node, Scene};
pub(crate) use slide::Slide;

#[derive(Clone, Debug, PartialEq)]
pub struct GraphLine {
    /// From the oldest to the newest. What isn't a number leaves a gap.
    pub values: Vec<f32>,
    pub color: Color,
    /// How strongly the line's color fills what is under it.
    pub fill: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GraphView {
    /// The first is on top.
    pub lines: Vec<GraphLine>,
    /// How many values there is room for.
    pub points: u32,
    /// The value at the top.
    pub most: f32,
    /// How many values ever arrived, by which the lines know how far to slide.
    pub count: u32,
    pub width: f32,
    /// Whether the lines slide along as values arrive.
    pub slides: bool,
}

impl Scene {
    pub fn set_graph(&mut self, node: Node, view: GraphView) {
        self.data_mut(node).graph = Some(Box::new(view));
        self.touch(node.0);
    }
}
