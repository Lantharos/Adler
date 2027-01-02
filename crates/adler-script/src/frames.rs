use std::borrow::Cow;
use std::collections::HashMap;

use adler_scene::{Color, Fit, Image, Node, Picture, Scene, Source};

use crate::Script;

pub struct Frame {
    pub name: Cow<'static, str>,
    pub image: Option<Image>,
}

struct Binding {
    name: String,
    fit: Fit,
    tint: Option<Color>,
    pixelated: bool,
}

#[derive(Default)]
pub(crate) struct Frames {
    latest: HashMap<Cow<'static, str>, Image>,
    bindings: HashMap<Node, Binding>,
}

impl Frames {
    pub(crate) fn remove(&mut self, node: Node) {
        self.bindings.remove(&node);
    }

    /// Shows the pictures that another script got.
    #[cfg(debug_assertions)]
    pub(crate) fn take_over(&mut self, other: &mut Self) {
        self.latest = std::mem::take(&mut other.latest);
    }

    pub(crate) fn bind(
        &mut self,
        node: Node,
        name: &str,
        fit: Fit,
        tint: Option<Color>,
        pixelated: bool,
    ) -> Option<Source> {
        self.bindings.insert(
            node,
            Binding {
                name: name.into(),
                fit,
                tint,
                pixelated,
            },
        );
        self.latest.get(name).cloned().map(Source::Pixels)
    }
}

impl Script {
    pub fn frame(&mut self, scene: &mut Scene, frame: Frame) {
        for (&node, binding) in &self.frames.bindings {
            if binding.name == frame.name {
                scene.set_image(
                    node,
                    frame.image.clone().map(|image| Picture {
                        source: Source::Pixels(image),
                        fit: binding.fit,
                        tint: binding.tint,
                        pixelated: binding.pixelated,
                    }),
                );
            }
        }
        if let Some(image) = frame.image {
            self.frames.latest.insert(frame.name, image);
        } else {
            self.frames.latest.remove(&frame.name);
        }
    }
}
