use std::borrow::Cow;
use std::sync::{Arc, Mutex};

use parley::{
    Alignment, AlignmentOptions, FontContext, FontFamilyName, FontStyle, FontWeight, GenericFamily,
    Layout, LayoutContext, LineHeight, StyleProperty,
};

use crate::layout::TextLayout;
use crate::span::{TextSpan, Within};

const ELLIPSIS: &str = "…";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextAlign {
    #[default]
    Start,
    Center,
    End,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Truncate {
    #[default]
    None,
    End,
    Middle,
}

const TABULAR: &str = "\"tnum\" on";
const PLAIN_CODE: &str = "\"calt\" off, \"liga\" off";
const TABULAR_CODE: &str = "\"tnum\" on, \"calt\" off, \"liga\" off";
const MAX_CACHED_ELLIPSES: usize = 64;
const MAX_INTERNED_FAMILIES: usize = 256;
const MAX_FAMILY_NAME_LEN: usize = 128;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FontFamily {
    #[default]
    Sans,
    Mono,
    Emoji,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextStyle {
    pub named_family: Option<&'static str>,
    pub size: f32,
    pub weight: f32,
    pub align: TextAlign,
    pub truncate: Truncate,
    pub tracking: f32,
    pub line_height: Option<f32>,
    pub tabular: bool,
    pub family: FontFamily,
}

/// The one copy of a font family name kept for the life of the process, so styles naming it stay `Copy`.
pub fn family(name: &str) -> &'static str {
    static NAMES: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
    let mut names = NAMES
        .lock()
        .expect("no thread panics while naming a family");
    if let Some(known) = names.iter().find(|known| **known == name) {
        return known;
    }
    if names.len() >= MAX_INTERNED_FAMILIES || name.len() > MAX_FAMILY_NAME_LEN {
        return "";
    }
    let kept: &'static str = Box::leak(name.into());
    names.push(kept);
    kept
}

impl Default for TextStyle {
    fn default() -> Self {
        Self {
            named_family: None,
            size: 14.0,
            weight: 400.0,
            align: TextAlign::Start,
            truncate: Truncate::None,
            tracking: 0.0,
            line_height: None,
            tabular: false,
            family: FontFamily::Sans,
        }
    }
}

pub struct TextSystem {
    scale: f32,
    fonts: FontContext,
    layouts: LayoutContext<Within>,
    ellipses: Vec<(TextStyle, Arc<Layout<Within>>)>,
}

impl Default for TextSystem {
    fn default() -> Self {
        Self {
            scale: 1.0,
            fonts: FontContext::new(),
            layouts: LayoutContext::new(),
            ellipses: Vec::new(),
        }
    }
}

impl TextSystem {
    pub fn set_scale(&mut self, scale: f32) {
        self.scale = scale;
        self.ellipses.clear();
    }

    pub fn layout(&mut self, text: &str, style: TextStyle, spans: &[TextSpan]) -> TextLayout {
        let layout = self.shape(text, style, spans);
        let unconstrained_width = layout.width();
        TextLayout {
            layout,
            ellipsis: (style.truncate != Truncate::None).then(|| self.ellipsis(style)),
            middle: style.truncate == Truncate::Middle,
            max_width: None,
            aligned_in: unconstrained_width,
            unconstrained_width,
            align: style.align,
        }
    }

    fn ellipsis(&mut self, style: TextStyle) -> Arc<Layout<Within>> {
        if let Some((_, known)) = self.ellipses.iter().find(|(known, _)| *known == style) {
            return known.clone();
        }
        if self.ellipses.len() == MAX_CACHED_ELLIPSES {
            self.ellipses.clear();
        }
        let shaped = Arc::new(self.shape(ELLIPSIS, style, &[]));
        self.ellipses.push((style, shaped.clone()));
        shaped
    }

    pub(crate) fn scale(&self) -> f32 {
        self.scale
    }

    pub(crate) fn shape(
        &mut self,
        text: &str,
        style: TextStyle,
        spans: &[TextSpan],
    ) -> Layout<Within> {
        let size = style.size * self.scale;
        let mut builder = self
            .layouts
            .ranged_builder(&mut self.fonts, text, 1.0, true);
        let family = match style.family {
            FontFamily::Sans => GenericFamily::SansSerif,
            FontFamily::Mono => GenericFamily::Monospace,
            FontFamily::Emoji => GenericFamily::Emoji,
        };
        let generic = FontFamilyName::Generic(family);
        builder.push_default(StyleProperty::FontFamily(match style.named_family {
            Some(name) => {
                parley::FontFamily::List(Cow::Owned(vec![FontFamilyName::named(name), generic]))
            }
            None => parley::FontFamily::Single(generic),
        }));
        builder.push_default(StyleProperty::FontSize(size));
        builder.push_default(StyleProperty::FontWeight(FontWeight::new(style.weight)));
        builder.push_default(StyleProperty::LetterSpacing(style.tracking * size));
        if let Some(height) = style.line_height {
            builder.push_default(StyleProperty::LineHeight(LineHeight::MetricsRelative(
                height,
            )));
        }
        match (style.tabular, style.family == FontFamily::Mono) {
            (true, true) => {
                builder.push_default(StyleProperty::FontFeatures(TABULAR_CODE.into()));
            }
            (true, false) => {
                builder.push_default(StyleProperty::FontFeatures(TABULAR.into()));
            }
            (false, true) => {
                builder.push_default(StyleProperty::FontFeatures(PLAIN_CODE.into()));
            }
            (false, false) => {}
        }
        for (index, span) in spans.iter().enumerate() {
            let range = || span.range.clone();
            builder.push(StyleProperty::Brush(Within(index as u32 + 1)), range());
            if let Some(weight) = span.weight {
                builder.push(StyleProperty::FontWeight(FontWeight::new(weight)), range());
            }
            if span.italic {
                builder.push(StyleProperty::FontStyle(FontStyle::Italic), range());
            }
            if span.mono {
                let mono = FontFamilyName::Generic(GenericFamily::Monospace);
                builder.push(
                    StyleProperty::FontFamily(parley::FontFamily::Single(mono)),
                    range(),
                );
                builder.push(StyleProperty::FontFeatures(PLAIN_CODE.into()), range());
            }
        }
        let mut layout = builder.build(text);
        let alignment = match style.align {
            TextAlign::Start => Alignment::Start,
            TextAlign::Center => Alignment::Center,
            TextAlign::End => Alignment::End,
        };
        layout.set_alignment(alignment, AlignmentOptions::default());
        layout.break_all_lines(None);
        layout
    }
}
