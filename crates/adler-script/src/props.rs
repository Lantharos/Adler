use adler_scene::taffy::prelude::*;
use adler_scene::taffy::{Dimension, LengthPercentage, LengthPercentageAuto};
use adler_scene::{Border, Color, TextAlign, Typography, Visual};

pub(crate) struct Props {
    pub(crate) layout: Style,
    pub(crate) visual: Visual,
    pub(crate) hover: Option<Visual>,
    pub(crate) pressed: Option<Visual>,
    pub(crate) typography: Typography,
}

enum Length {
    Pixels(f32),
    Percent(f32),
}

struct Reader<'a, 's, 'i> {
    scope: &'a mut v8::PinScope<'s, 'i>,
    object: v8::Local<'s, v8::Object>,
}

impl Props {
    pub(crate) fn decode(scope: &mut v8::PinScope, value: v8::Local<v8::Value>) -> Self {
        let object = value.to_object(scope).expect("styles are objects");
        let mut read = Reader { scope, object };
        let mut layout = Style {
            display: match read.string("display").as_deref() {
                Some("grid") => Display::Grid,
                Some("none") => Display::None,
                _ => Display::Flex,
            },
            flex_direction: match read.string("direction").as_deref() {
                Some("column") => FlexDirection::Column,
                _ => FlexDirection::Row,
            },
            flex_wrap: if read.boolean("wrap") {
                FlexWrap::Wrap
            } else {
                FlexWrap::NoWrap
            },
            flex_grow: read.number("grow").unwrap_or(0.0),
            flex_shrink: read.number("shrink").unwrap_or(1.0),
            align_items: read
                .string("align")
                .map_or(AlignItems::default(), |value| align(&value)),
            justify_content: read
                .string("justify")
                .map_or(JustifyContent::default(), |value| justify(&value)),
            ..Default::default()
        };
        let gap = read.number("gap").unwrap_or(0.0);
        layout.gap = Size {
            width: length(gap),
            height: length(gap),
        };
        if let Some([top, right, bottom, left]) = read.box_sides("padding") {
            layout.padding = Rect {
                top: length(top),
                right: length(right),
                bottom: length(bottom),
                left: length(left),
            };
        }
        if let Some([top, right, bottom, left]) = read.box_sides("margin") {
            layout.margin = Rect {
                top: margin(top),
                right: margin(right),
                bottom: margin(bottom),
                left: margin(left),
            };
        }
        layout.size = Size {
            width: read.dimension("width"),
            height: read.dimension("height"),
        };
        layout.min_size = Size {
            width: read.bound("minWidth"),
            height: read.bound("minHeight"),
        };
        layout.max_size = Size {
            width: read.bound("maxWidth"),
            height: read.bound("maxHeight"),
        };

        let border_width = read.number("borderWidth").unwrap_or(0.0);
        layout.border = Rect {
            top: length(border_width),
            right: length(border_width),
            bottom: length(border_width),
            left: length(border_width),
        };
        let visual = Visual {
            background: read.color("background").unwrap_or_default(),
            border: Border {
                width: border_width,
                color: read.color("borderColor").unwrap_or_default(),
            },
            radius: read.number("radius").unwrap_or(0.0),
            glass: read.boolean("glass"),
        };
        let hover = read.surface("hover", visual);
        let pressed = read.surface("pressed", visual);
        let typography = Typography {
            size: read.number("fontSize"),
            weight: read.number("fontWeight"),
            align: read.string("textAlign").map(|align| match align.as_str() {
                "center" => TextAlign::Center,
                "end" => TextAlign::End,
                _ => TextAlign::Start,
            }),
            color: read.color("color"),
        };
        Self {
            layout,
            visual,
            hover,
            pressed,
            typography,
        }
    }
}

impl<'s> Reader<'_, 's, '_> {
    fn get(&mut self, key: &str) -> Option<v8::Local<'s, v8::Value>> {
        let key = v8::String::new(self.scope, key).expect("keys are short");
        self.object
            .get(self.scope, key.into())
            .filter(|value| !value.is_undefined())
    }

    fn number(&mut self, key: &str) -> Option<f32> {
        let value = self.get(key)?;
        value
            .is_number()
            .then(|| value.number_value(self.scope).expect("checked number") as f32)
    }

    fn boolean(&mut self, key: &str) -> bool {
        self.get(key).is_some_and(|value| value.is_true())
    }

    fn string(&mut self, key: &str) -> Option<String> {
        let value = self.get(key)?;
        value
            .is_string()
            .then(|| value.to_rust_string_lossy(self.scope))
    }

    fn color(&mut self, key: &str) -> Option<Color> {
        self.string(key).and_then(|hex| parse_color(&hex))
    }

    fn dimension(&mut self, key: &str) -> Dimension {
        match self.length(key) {
            Some(Length::Pixels(pixels)) => Dimension::length(pixels),
            Some(Length::Percent(percent)) => Dimension::percent(percent),
            None => Dimension::auto(),
        }
    }

    fn bound(&mut self, key: &str) -> LengthPercentageAuto {
        match self.length(key) {
            Some(Length::Pixels(pixels)) => LengthPercentageAuto::length(pixels),
            Some(Length::Percent(percent)) => LengthPercentageAuto::percent(percent),
            None => LengthPercentageAuto::auto(),
        }
    }

    fn length(&mut self, key: &str) -> Option<Length> {
        let value = self.get(key)?;
        if value.is_number() {
            return Some(Length::Pixels(value.number_value(self.scope)? as f32));
        }
        let text = value.to_rust_string_lossy(self.scope);
        let percent = text.strip_suffix('%')?.parse::<f32>().ok()?;
        Some(Length::Percent(percent / 100.0))
    }

    fn box_sides(&mut self, key: &str) -> Option<[f32; 4]> {
        let array = v8::Local::<v8::Array>::try_from(self.get(key)?).ok()?;
        let mut sides = [0.0; 4];
        for (index, side) in sides.iter_mut().enumerate() {
            let value = array.get_index(self.scope, index as u32)?;
            *side = value.number_value(self.scope)? as f32;
        }
        Some(sides)
    }

    fn surface(&mut self, key: &str, base: Visual) -> Option<Visual> {
        let object = self.get(key)?.to_object(self.scope)?;
        let mut nested = Reader {
            scope: self.scope,
            object,
        };
        Some(Visual {
            background: nested.color("background").unwrap_or(base.background),
            border: Border {
                color: nested.color("borderColor").unwrap_or(base.border.color),
                ..base.border
            },
            ..base
        })
    }
}

fn length(value: f32) -> LengthPercentage {
    LengthPercentage::length(value)
}

fn margin(value: f32) -> LengthPercentageAuto {
    LengthPercentageAuto::length(value)
}

fn align(value: &str) -> AlignItems {
    match value {
        "start" => AlignItems::START,
        "center" => AlignItems::CENTER,
        "end" => AlignItems::END,
        "stretch" => AlignItems::STRETCH,
        _ => AlignItems::default(),
    }
}

fn justify(value: &str) -> JustifyContent {
    match value {
        "start" => JustifyContent::START,
        "center" => JustifyContent::CENTER,
        "end" => JustifyContent::END,
        "stretch" => JustifyContent::STRETCH,
        "between" => JustifyContent::SPACE_BETWEEN,
        "around" => JustifyContent::SPACE_AROUND,
        "evenly" => JustifyContent::SPACE_EVENLY,
        _ => JustifyContent::default(),
    }
}

pub(crate) fn parse_color(hex: &str) -> Option<Color> {
    let digits = hex.strip_prefix('#')?;
    let expanded: String = match digits.len() {
        3 => digits
            .chars()
            .flat_map(|digit| [digit, digit])
            .chain("ff".chars())
            .collect(),
        6 => format!("{digits}ff"),
        8 => digits.to_owned(),
        _ => return None,
    };
    let value = u32::from_str_radix(&expanded, 16).ok()?;
    Some(Color::hex(value >> 8).with_alpha((value & 0xff) as f32 / 255.0))
}
