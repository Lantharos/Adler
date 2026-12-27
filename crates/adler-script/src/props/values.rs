use adler_scene::taffy::prelude::*;
use adler_scene::taffy::{Dimension, LengthPercentage, LengthPercentageAuto};
use adler_scene::{Color, Jump, Shadow};

enum Length {
    Pixels(f32),
    Percent(f32),
}

pub(super) fn as_number(scope: &mut v8::PinScope, value: v8::Local<v8::Value>) -> Option<f32> {
    value
        .is_number()
        .then(|| value.number_value(scope))
        .flatten()
        .map(|n| n as f32)
}

pub(super) fn as_color(scope: &mut v8::PinScope, value: v8::Local<v8::Value>) -> Option<Color> {
    value
        .is_string()
        .then(|| parse_color(&value.to_rust_string_lossy(scope)))
        .flatten()
}

fn as_length(scope: &mut v8::PinScope, value: v8::Local<v8::Value>) -> Option<Length> {
    if value.is_number() {
        return Some(Length::Pixels(value.number_value(scope)? as f32));
    }
    let text = value.to_rust_string_lossy(scope);
    let percent = text.strip_suffix('%')?.parse::<f32>().ok()?;
    Some(Length::Percent(percent / 100.0))
}

pub(super) fn as_dimension(scope: &mut v8::PinScope, value: v8::Local<v8::Value>) -> Dimension {
    match as_length(scope, value) {
        Some(Length::Pixels(pixels)) => Dimension::length(pixels),
        Some(Length::Percent(percent)) => Dimension::percent(percent),
        None => Dimension::auto(),
    }
}

pub(super) fn as_bound(
    scope: &mut v8::PinScope,
    value: v8::Local<v8::Value>,
) -> LengthPercentageAuto {
    match as_length(scope, value) {
        Some(Length::Pixels(pixels)) => LengthPercentageAuto::length(pixels),
        Some(Length::Percent(percent)) => LengthPercentageAuto::percent(percent),
        None => LengthPercentageAuto::auto(),
    }
}

pub(super) fn as_sides<const N: usize>(
    scope: &mut v8::PinScope,
    value: v8::Local<v8::Value>,
) -> Option<[f32; N]> {
    let array = v8::Local::<v8::Array>::try_from(value).ok()?;
    let mut sides = [0.0; N];
    for (index, side) in sides.iter_mut().enumerate() {
        let entry = array.get_index(scope, index as u32)?;
        *side = entry.number_value(scope)? as f32;
    }
    Some(sides)
}

pub(super) fn as_inset(
    scope: &mut v8::PinScope,
    value: v8::Local<v8::Value>,
) -> Option<[LengthPercentageAuto; 4]> {
    let array = v8::Local::<v8::Array>::try_from(value).ok()?;
    let mut sides = [LengthPercentageAuto::auto(); 4];
    for (index, side) in sides.iter_mut().enumerate() {
        let entry = array.get_index(scope, index as u32)?;
        if entry.is_number() {
            *side = margin(entry.number_value(scope)? as f32);
        }
    }
    Some(sides)
}

pub(super) fn as_jump(scope: &mut v8::PinScope, value: v8::Local<v8::Value>) -> Option<Jump> {
    let object = value.to_object(scope)?;
    let field = |name: &str| {
        let key = v8::String::new(scope, name)?;
        object.get(scope, key.into()).filter(|v| !v.is_undefined())
    };
    let (id, x, y, going) = (field("id")?, field("x"), field("y"), field("going")?);
    let mut reach = |value: Option<v8::Local<v8::Value>>| {
        value
            .and_then(|value| as_number(scope, value))
            .unwrap_or_default()
    };
    Some(Jump {
        reach: [reach(x), reach(y)],
        id: id.to_rust_string_lossy(scope),
        going: going.boolean_value(scope),
    })
}

pub(super) fn as_shadow(scope: &mut v8::PinScope, value: v8::Local<v8::Value>) -> Option<Shadow> {
    let object = value.to_object(scope)?;
    let names = object.get_own_property_names(scope, v8::GetPropertyNamesArgs::default())?;
    let mut x = 0.0f32;
    let mut y = 0.0f32;
    let mut blur = 0.0f32;
    let mut spread = 0.0f32;
    let mut color = None;
    for index in 0..names.length() {
        let Some(key_val) = names.get_index(scope, index) else {
            continue;
        };
        let Some(val) = object.get(scope, key_val).filter(|v| !v.is_undefined()) else {
            continue;
        };
        match key_val.to_rust_string_lossy(scope).as_str() {
            "x" => {
                if let Some(n) = as_number(scope, val) {
                    x = n;
                }
            }
            "y" => {
                if let Some(n) = as_number(scope, val) {
                    y = n;
                }
            }
            "blur" => {
                if let Some(n) = as_number(scope, val) {
                    blur = n.max(0.0);
                }
            }
            "spread" => {
                if let Some(n) = as_number(scope, val) {
                    spread = n.max(0.0);
                }
            }
            "color" => color = as_color(scope, val),
            _ => {}
        }
    }
    Some(Shadow {
        x,
        y,
        blur,
        spread,
        color: color?,
    })
}

pub(super) fn length(value: f32) -> LengthPercentage {
    LengthPercentage::length(value)
}

pub(super) fn margin(value: f32) -> LengthPercentageAuto {
    LengthPercentageAuto::length(value)
}

pub(super) fn align(value: &str) -> AlignItems {
    match value {
        "start" => AlignItems::START,
        "center" => AlignItems::CENTER,
        "end" => AlignItems::END,
        "stretch" => AlignItems::STRETCH,
        _ => AlignItems::default(),
    }
}

pub(super) fn justify(value: &str) -> JustifyContent {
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

fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn hex_byte(hi: u8, lo: u8) -> Option<u8> {
    Some((hex_nibble(hi)? << 4) | hex_nibble(lo)?)
}

pub(crate) fn parse_color(hex: &str) -> Option<Color> {
    let bytes = hex.strip_prefix('#')?.as_bytes();
    let (r, g, b, a) = match *bytes {
        [r, g, b] => (hex_byte(r, r)?, hex_byte(g, g)?, hex_byte(b, b)?, 0xff),
        [r0, r1, g0, g1, b0, b1] => (
            hex_byte(r0, r1)?,
            hex_byte(g0, g1)?,
            hex_byte(b0, b1)?,
            0xff,
        ),
        [r0, r1, g0, g1, b0, b1, a0, a1] => (
            hex_byte(r0, r1)?,
            hex_byte(g0, g1)?,
            hex_byte(b0, b1)?,
            hex_byte(a0, a1)?,
        ),
        _ => return None,
    };
    let rgb = (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b);
    Some(Color::hex(rgb).with_alpha(f32::from(a) / 255.0))
}
