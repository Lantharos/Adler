use adler_text::TextStyle;
use taffy::Style;

use crate::{Color, Fit, Image};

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
    pub glass: bool,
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

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct States {
    pub(crate) hover: Option<Visual>,
    pub(crate) pressed: Option<Visual>,
    pub(crate) listening: bool,
}

impl States {
    pub(crate) fn hit_testable(&self) -> bool {
        self.listening || self.hover.is_some() || self.pressed.is_some()
    }
}

pub struct Element {
    pub(crate) layout: Style,
    pub(crate) visual: Visual,
    pub(crate) states: States,
    pub(crate) text: Option<ElementText>,
    pub(crate) image: Option<(Image, Fit)>,
}

impl Element {
    pub fn new(layout: Style) -> Self {
        Self {
            layout,
            visual: Visual::default(),
            states: States::default(),
            text: None,
            image: None,
        }
    }

    pub fn image(mut self, image: Image, fit: Fit) -> Self {
        self.image = Some((image, fit));
        self
    }

    pub fn visual(mut self, visual: Visual) -> Self {
        self.visual = visual;
        self
    }

    pub fn hover(mut self, visual: Visual) -> Self {
        self.states.hover = Some(visual);
        self
    }

    pub fn pressed(mut self, visual: Visual) -> Self {
        self.states.pressed = Some(visual);
        self
    }

    pub fn listening(mut self) -> Self {
        self.states.listening = true;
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
