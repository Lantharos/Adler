use adler_text::{FontFamily, TextAlign, TextStyle};
use taffy::NodeId;

use crate::{Color, Node, Scene};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Typography {
    pub size: Option<f32>,
    pub weight: Option<f32>,
    pub align: Option<TextAlign>,
    pub color: Option<Color>,
    pub truncate: Option<bool>,
    pub tracking: Option<f32>,
    pub tabular: Option<bool>,
    pub family: Option<FontFamily>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ResolvedTypography {
    pub(crate) style: TextStyle,
    pub(crate) color: Color,
}

impl Default for ResolvedTypography {
    fn default() -> Self {
        Self {
            style: TextStyle::default(),
            color: Color::hex(0x000000),
        }
    }
}

impl ResolvedTypography {
    pub(crate) fn inherit(self, own: Typography) -> Self {
        Self {
            style: TextStyle {
                size: own.size.unwrap_or(self.style.size),
                weight: own.weight.unwrap_or(self.style.weight),
                align: own.align.unwrap_or(self.style.align),
                truncate: own.truncate.unwrap_or(self.style.truncate),
                tracking: own.tracking.unwrap_or(self.style.tracking),
                tabular: own.tabular.unwrap_or(self.style.tabular),
                family: own.family.unwrap_or(self.style.family),
            },
            color: own.color.unwrap_or(self.color),
        }
    }
}

impl Scene {
    pub fn set_typography(&mut self, node: Node, typography: Typography) {
        let data = self.data_mut(node);
        if data.typography == typography {
            return;
        }
        let shaping_changed = data.typography.size != typography.size
            || data.typography.weight != typography.weight
            || data.typography.align != typography.align
            || data.typography.truncate != typography.truncate
            || data.typography.tracking != typography.tracking
            || data.typography.tabular != typography.tabular
            || data.typography.family != typography.family;
        data.typography = typography;
        self.touch(node.0);
        if shaping_changed {
            self.reshape_below(node.0);
        }
    }

    pub(crate) fn resolved_typography(&self, id: NodeId) -> ResolvedTypography {
        let mut chain = vec![id];
        while let Some(parent) = self
            .tree
            .parent(*chain.last().expect("chain starts with id"))
        {
            chain.push(parent);
        }
        chain
            .iter()
            .rev()
            .fold(ResolvedTypography::default(), |inherited, &id| {
                let data = self
                    .tree
                    .get_node_context(id)
                    .expect("every node carries its data");
                inherited.inherit(data.typography)
            })
    }

    fn reshape_below(&mut self, id: NodeId) {
        let children = self.tree.children(id).expect("node belongs to this scene");
        if let Some(text) = &mut self
            .tree
            .get_node_context_mut(id)
            .expect("every node carries its data")
            .text
        {
            text.layout = None;
            self.tree
                .mark_dirty(id)
                .expect("node belongs to this scene");
            self.touch_layout(id);
        }
        for child in children {
            self.reshape_below(child);
        }
    }
}
