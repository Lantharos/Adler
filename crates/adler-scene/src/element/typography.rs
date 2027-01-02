use adler_text::{FontFamily, TextAlign, TextStyle, Truncate};
use taffy::style::{AlignContentKeyword, AlignItemsKeyword};
use taffy::{FlexDirection, NodeId, Point, Style};

use crate::{Color, Node, Scene};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow {
    pub x: f32,
    pub y: f32,
    pub blur: f32,
    pub spread: f32,
    pub color: Color,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Typography {
    pub named_family: Option<&'static str>,
    pub size: Option<f32>,
    pub weight: Option<f32>,
    pub align: Option<TextAlign>,
    pub color: Option<Color>,
    pub truncate: Option<Truncate>,
    pub tracking: Option<f32>,
    pub line_height: Option<f32>,
    pub tabular: Option<bool>,
    pub family: Option<FontFamily>,
    pub text_shadow: Option<Shadow>,
    pub icon_shadow: Option<Shadow>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ResolvedTypography {
    pub(crate) style: TextStyle,
    pub(crate) color: Color,
    pub(crate) text_shadow: Option<Shadow>,
    pub(crate) icon_shadow: Option<Shadow>,
}

impl Default for ResolvedTypography {
    fn default() -> Self {
        Self {
            style: TextStyle::default(),
            color: Color::hex(0x000000),
            text_shadow: None,
            icon_shadow: None,
        }
    }
}

impl ResolvedTypography {
    pub(crate) fn inherit(self, own: Typography) -> Self {
        Self {
            style: TextStyle {
                named_family: own.named_family.or(self.style.named_family),
                size: own.size.unwrap_or(self.style.size),
                weight: own.weight.unwrap_or(self.style.weight),
                align: own.align.unwrap_or(self.style.align),
                truncate: own.truncate.unwrap_or(self.style.truncate),
                tracking: own.tracking.unwrap_or(self.style.tracking),
                line_height: own.line_height.or(self.style.line_height),
                tabular: own.tabular.unwrap_or(self.style.tabular),
                family: own.family.unwrap_or(self.style.family),
            },
            color: own.color.unwrap_or(self.color),
            text_shadow: own.text_shadow.or(self.text_shadow),
            icon_shadow: own.icon_shadow.or(self.icon_shadow),
        }
    }
}

impl Typography {
    pub fn style(self) -> TextStyle {
        ResolvedTypography::default().inherit(self).style
    }
}

/// How much of the room around its text a box puts before it on each axis,
/// where the box places the text the way it would place a child.
pub(crate) fn share_of_room(style: &Style) -> Point<Option<f32>> {
    let along = match style.justify_content.keyword {
        AlignContentKeyword::Normal => None,
        AlignContentKeyword::Center
        | AlignContentKeyword::SpaceAround
        | AlignContentKeyword::SpaceEvenly => Some(0.5),
        AlignContentKeyword::End | AlignContentKeyword::FlexEnd => Some(1.0),
        _ => Some(0.0),
    };
    let across = match style.align_items.keyword {
        AlignItemsKeyword::Center => Some(0.5),
        AlignItemsKeyword::End | AlignItemsKeyword::FlexEnd => Some(1.0),
        AlignItemsKeyword::Start | AlignItemsKeyword::FlexStart => Some(0.0),
        _ => None,
    };
    match style.flex_direction {
        FlexDirection::Row | FlexDirection::RowReverse => Point {
            x: along,
            y: across,
        },
        FlexDirection::Column | FlexDirection::ColumnReverse => Point {
            x: across,
            y: along,
        },
    }
}

impl Scene {
    pub fn set_typography(&mut self, node: Node, typography: Typography) {
        let data = self.data_mut(node);
        if data.typography == typography {
            return;
        }
        let shaping_changed = data.typography.named_family != typography.named_family
            || data.typography.size != typography.size
            || data.typography.weight != typography.weight
            || data.typography.align != typography.align
            || data.typography.truncate != typography.truncate
            || data.typography.tracking != typography.tracking
            || data.typography.line_height != typography.line_height
            || data.typography.tabular != typography.tabular
            || data.typography.family != typography.family;
        data.typography = typography;
        self.touch(node.0);
        if shaping_changed {
            self.reshape_below(node.0);
        }
    }

    pub fn reshape(&mut self) {
        for root in self.roots.keys().copied().collect::<Vec<_>>() {
            self.reshape_below(root);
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
