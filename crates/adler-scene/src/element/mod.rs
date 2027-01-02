mod color;
mod typography;

use adler_text::TextStyle;
use taffy::Style;

use crate::{Fit, GlassScheme, Image, Picture, Source};
pub use color::Color;
pub(crate) use typography::{ResolvedTypography, share_of_room};
pub use typography::{Shadow, Typography};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Border {
    pub width: f32,
    pub color: Color,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transform {
    pub x: f32,
    pub y: f32,
    pub scale: f32,
    pub rotate: f32,
}

impl Default for Transform {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            scale: 1.0,
            rotate: 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Visual {
    pub background: Color,
    pub background_fade: Option<crate::Side>,
    pub border: Border,
    pub radius: f32,
    /// Keeps the radius when corners are square.
    pub round: bool,
    pub scroll_fade: [f32; 2],
    pub glass: bool,
    pub glass_shade: Option<f32>,
    pub glass_scheme: Option<GlassScheme>,
    pub lens: bool,
    pub transform: Transform,
    pub opacity: f32,
    pub squeeze: bool,
    pub tint: Option<Color>,
    pub shadow: Option<Shadow>,
}

impl Default for Visual {
    fn default() -> Self {
        Self {
            background: Color::default(),
            background_fade: None,
            border: Border::default(),
            radius: 0.0,
            round: false,
            scroll_fade: [0.0; 2],
            glass: false,
            glass_shade: None,
            glass_scheme: None,
            lens: false,
            transform: Transform::default(),
            opacity: 1.0,
            squeeze: false,
            tint: None,
            shadow: None,
        }
    }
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
pub struct Variants {
    pub hover: Option<Visual>,
    pub pressed: Option<Visual>,
    pub group_hover: Option<Visual>,
    pub group_pressed: Option<Visual>,
    pub starting: Option<Visual>,
    pub group: bool,
}

impl Variants {
    pub(crate) fn styled(&self) -> bool {
        self.hover.is_some()
            || self.pressed.is_some()
            || self.group_hover.is_some()
            || self.group_pressed.is_some()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Listen {
    Click,
    Drag,
    Scroll,
    SmoothScroll,
    Sideways,
    Menu,
    Hover,
    Files,
    Layout,
    GiveFiles,
    Move,
    MiddleClick,
    Place,
    Visibility,
    Select,
    Pointer,
    Text,
}

impl Listen {
    const fn bit(self) -> u32 {
        1 << self as u32
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Listens(u32);

impl Listens {
    pub(crate) fn add(&mut self, listen: Listen) {
        self.0 |= listen.bit();
    }

    pub(crate) fn has(self, listen: Listen) -> bool {
        self.0 & listen.bit() != 0
    }

    fn pointer(self) -> bool {
        self.0 & !(Listen::Layout.bit() | Listen::Place.bit() | Listen::Visibility.bit()) != 0
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct States {
    pub(crate) variants: Variants,
    pub(crate) listens: Listens,
}

impl States {
    pub(crate) fn hit_testable(&self) -> bool {
        self.listens.pointer() || self.variants.hover.is_some() || self.variants.pressed.is_some()
    }
}

pub struct Element {
    pub(crate) layout: Style,
    pub(crate) visual: Visual,
    pub(crate) states: States,
    pub(crate) text: Option<ElementText>,
    pub(crate) image: Option<Picture>,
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
        self.image = Some(Picture {
            source: Source::Pixels(image),
            fit,
            tint: None,
            pixelated: false,
        });
        self
    }

    pub fn visual(mut self, visual: Visual) -> Self {
        self.visual = visual;
        self
    }

    pub fn hover(mut self, visual: Visual) -> Self {
        self.states.variants.hover = Some(visual);
        self
    }

    pub fn pressed(mut self, visual: Visual) -> Self {
        self.states.variants.pressed = Some(visual);
        self
    }

    pub fn listening(mut self, listen: Listen) -> Self {
        self.states.listens.add(listen);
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
