use adler_text::TextStyle;
use taffy::Style;

use crate::Color;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Border {
    pub width: f32,
    pub color: Color,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Visual {
    pub background: Color,
    pub border: Border,
    pub radius: f32,
}

impl Visual {
    pub(crate) fn is_visible(&self) -> bool {
        self.background.is_visible() || (self.border.width > 0.0 && self.border.color.is_visible())
    }
}

pub struct ElementText {
    pub(crate) content: String,
    pub(crate) style: TextStyle,
    pub(crate) color: Color,
}

pub struct Element {
    pub(crate) layout: Style,
    pub(crate) visual: Visual,
    pub(crate) text: Option<ElementText>,
}

impl Element {
    pub fn new(layout: Style) -> Self {
        Self {
            layout,
            visual: Visual::default(),
            text: None,
        }
    }

    pub fn visual(mut self, visual: Visual) -> Self {
        self.visual = visual;
        self
    }

    pub fn text(mut self, content: impl Into<String>, style: TextStyle, color: Color) -> Self {
        self.text = Some(ElementText {
            content: content.into(),
            style,
            color,
        });
        self
    }
}
