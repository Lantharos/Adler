use adler_scene::taffy::prelude::*;
use adler_scene::taffy::{Dimension, LengthPercentage, LengthPercentageAuto, Overflow, Point};
use std::time::Duration;

use adler_scene::{
    Border, Color, FontFamily, GlassScheme, MorphEdge, Motion, Shadow, Spring, TextAlign,
    Transform, Typography, Variants, Visual, family,
};

const MAX_DELAY_MS: f32 = 3_600_000.0;

pub(crate) struct Props {
    pub(crate) layout: Style,
    pub(crate) visual: Visual,
    pub(crate) variants: Variants,
    pub(crate) motion: Motion,
    pub(crate) typography: Typography,
}

enum Length {
    Pixels(f32),
    Percent(f32),
}

impl Default for Props {
    fn default() -> Self {
        Self {
            layout: Style {
                display: Display::Flex,
                flex_direction: FlexDirection::Row,
                flex_wrap: FlexWrap::NoWrap,
                position: Position::Relative,
                flex_grow: 0.0,
                flex_shrink: 1.0,
                ..Default::default()
            },
            visual: Visual::default(),
            variants: Variants::default(),
            motion: Motion::default(),
            typography: Typography::default(),
        }
    }
}

impl Props {
    pub(crate) fn decode(scope: &mut v8::PinScope, value: v8::Local<v8::Value>) -> Self {
        let Some(object) = value.to_object(scope) else {
            return Self::default();
        };
        let Some(names) = object.get_own_property_names(scope, v8::GetPropertyNamesArgs::default())
        else {
            return Self::default();
        };
        let mut props = Self::default();
        let mut spring = Spring::SNAPPY;
        let mut settle_duration: Option<f32> = None;
        let mut hover = None;
        let mut pressed = None;
        let mut group_hover = None;
        let mut group_pressed = None;
        let mut starting = None;

        for index in 0..names.length() {
            let Some(key_val) = names.get_index(scope, index) else {
                continue;
            };
            let Some(val) = object.get(scope, key_val).filter(|v| !v.is_undefined()) else {
                continue;
            };
            let key = key_val.to_rust_string_lossy(scope);
            match key.as_str() {
                "display" => {
                    props.layout.display = match val.to_rust_string_lossy(scope).as_str() {
                        "grid" => Display::Grid,
                        "none" => Display::None,
                        _ => Display::Flex,
                    };
                }
                "direction" => {
                    props.layout.flex_direction = match val.to_rust_string_lossy(scope).as_str() {
                        "column" => FlexDirection::Column,
                        _ => FlexDirection::Row,
                    };
                }
                "wrap" => {
                    props.layout.flex_wrap = if val.is_true() {
                        FlexWrap::Wrap
                    } else {
                        FlexWrap::NoWrap
                    };
                }
                "position" => {
                    props.layout.position = match val.to_rust_string_lossy(scope).as_str() {
                        "absolute" => Position::Absolute,
                        _ => Position::Relative,
                    };
                }
                "grow" => {
                    if let Some(n) = as_number(scope, val) {
                        props.layout.flex_grow = n;
                    }
                }
                "shrink" => {
                    if let Some(n) = as_number(scope, val) {
                        props.layout.flex_shrink = n;
                    }
                }
                "align" => {
                    if val.is_string() {
                        props.layout.align_items = align(&val.to_rust_string_lossy(scope));
                    }
                }
                "justify" => {
                    if val.is_string() {
                        props.layout.justify_content = justify(&val.to_rust_string_lossy(scope));
                    }
                }
                "clip" => {
                    if val.is_true() {
                        props.layout.overflow = Point {
                            x: Overflow::Hidden,
                            y: Overflow::Hidden,
                        };
                    }
                }
                "gap" => {
                    if let Some(gap) = as_number(scope, val) {
                        props.layout.gap = Size {
                            width: length(gap),
                            height: length(gap),
                        };
                    }
                }
                "padding" => {
                    if let Some([top, right, bottom, left]) = as_sides::<4>(scope, val) {
                        props.layout.padding = Rect {
                            top: length(top),
                            right: length(right),
                            bottom: length(bottom),
                            left: length(left),
                        };
                    }
                }
                "margin" => {
                    if let Some([top, right, bottom, left]) = as_sides::<4>(scope, val) {
                        props.layout.margin = Rect {
                            top: margin(top),
                            right: margin(right),
                            bottom: margin(bottom),
                            left: margin(left),
                        };
                    }
                }
                "inset" => {
                    if let Some([top, right, bottom, left]) = as_inset(scope, val) {
                        props.layout.inset = Rect {
                            top,
                            right,
                            bottom,
                            left,
                        };
                    }
                }
                "width" => props.layout.size.width = as_dimension(scope, val),
                "height" => props.layout.size.height = as_dimension(scope, val),
                "minWidth" => props.layout.min_size.width = as_bound(scope, val),
                "minHeight" => props.layout.min_size.height = as_bound(scope, val),
                "maxWidth" => props.layout.max_size.width = as_bound(scope, val),
                "maxHeight" => props.layout.max_size.height = as_bound(scope, val),
                "borderWidth" => {
                    if let Some(width) = as_number(scope, val) {
                        props.layout.border = Rect {
                            top: length(width),
                            right: length(width),
                            bottom: length(width),
                            left: length(width),
                        };
                        props.visual.border.width = width;
                    }
                }
                "background" => {
                    if let Some(color) = as_color(scope, val) {
                        props.visual.background = color;
                    }
                }
                "borderColor" => {
                    if let Some(color) = as_color(scope, val) {
                        props.visual.border.color = color;
                    }
                }
                "radius" => {
                    if let Some(radius) = as_number(scope, val) {
                        props.visual.radius = radius;
                    }
                }
                "scrollFade" => {
                    if let Some(fade) = as_sides::<2>(scope, val) {
                        props.visual.scroll_fade = fade;
                    }
                }
                "glass" => props.visual.glass = val.is_true(),
                "glassShade" => props.visual.glass_shade = as_number(scope, val),
                "glassFade" => {
                    use adler_scene::Side;
                    props.visual.glass_fade = match val.to_rust_string_lossy(scope).as_str() {
                        "top" => Some(Side::Top),
                        "bottom" => Some(Side::Bottom),
                        "left" => Some(Side::Left),
                        "right" => Some(Side::Right),
                        _ => None,
                    };
                }
                "glassScheme" => {
                    if val.is_string() {
                        props.visual.glass_scheme = match val.to_rust_string_lossy(scope).as_str() {
                            "light" => Some(GlassScheme::Light),
                            "dark" => Some(GlassScheme::Dark),
                            _ => None,
                        };
                    }
                }
                "lens" => props.visual.lens = val.is_true(),
                "tint" => props.visual.tint = as_color(scope, val),
                "boxShadow" => props.visual.shadow = as_shadow(scope, val),
                "x" => {
                    if let Some(n) = as_number(scope, val) {
                        props.visual.transform.x = n;
                    }
                }
                "y" => {
                    if let Some(n) = as_number(scope, val) {
                        props.visual.transform.y = n;
                    }
                }
                "scale" => {
                    if let Some(n) = as_number(scope, val) {
                        props.visual.transform.scale = n;
                    }
                }
                "rotate" => {
                    if let Some(n) = as_number(scope, val) {
                        props.visual.transform.rotate = n;
                    }
                }
                "opacity" => {
                    if let Some(n) = as_number(scope, val) {
                        props.visual.opacity = n;
                    }
                }
                "squeeze" => props.visual.squeeze = val.is_true(),
                "hover" => hover = val.to_object(scope),
                "pressed" => pressed = val.to_object(scope),
                "groupHover" => group_hover = val.to_object(scope),
                "groupPressed" => group_pressed = val.to_object(scope),
                "starting" => starting = val.to_object(scope),
                "group" => props.variants.group = val.is_true(),
                "origin" => {
                    if let Some(origin) = as_sides::<2>(scope, val) {
                        props.motion.origin = origin;
                    }
                }
                "delay" => {
                    if let Some(ms) = as_number(scope, val)
                        && ms.is_finite()
                    {
                        props.motion.delay =
                            Duration::from_secs_f32(ms.clamp(0.0, MAX_DELAY_MS) / 1000.0);
                    }
                }
                "settle" => {
                    if val.is_string() {
                        spring = match val.to_rust_string_lossy(scope).as_str() {
                            "release" => Spring::RELEASE,
                            "thrown" => Spring::THROWN,
                            "arrive" => Spring::ARRIVE,
                            "follow" => Spring::FOLLOW,
                            "smooth" => Spring::SMOOTH,
                            _ => Spring::SNAPPY,
                        };
                    }
                }
                "settleDuration" => {
                    settle_duration = as_number(scope, val)
                        .filter(|duration| duration.is_finite())
                        .map(|duration| duration.clamp(0.0, MAX_DELAY_MS) / 1000.0);
                }
                "layoutId" => {
                    if val.is_string() {
                        props.motion.layout_id = Some(val.to_rust_string_lossy(scope));
                    }
                }
                "morph" => {
                    if val.is_string() {
                        props.motion.morph = match val.to_rust_string_lossy(scope).as_str() {
                            "top" => Some(MorphEdge::Top),
                            "bottom" => Some(MorphEdge::Bottom),
                            _ => None,
                        };
                    }
                }
                other => apply_typography_field(scope, &mut props.typography, other, val),
            }
        }

        props.motion.settle = Spring {
            duration: settle_duration.unwrap_or(spring.duration),
            ..spring
        };
        let base = props.visual;
        props.variants.hover = hover.map(|obj| decode_surface(scope, obj, base));
        props.variants.pressed = pressed.map(|obj| decode_surface(scope, obj, base));
        props.variants.group_hover = group_hover.map(|obj| decode_surface(scope, obj, base));
        props.variants.group_pressed = group_pressed.map(|obj| decode_surface(scope, obj, base));
        props.variants.starting = starting.map(|obj| decode_surface(scope, obj, base));
        props
    }

    pub(crate) fn typography(scope: &mut v8::PinScope, value: v8::Local<v8::Value>) -> Typography {
        let Some(object) = value.to_object(scope) else {
            return Typography::default();
        };
        let Some(names) = object.get_own_property_names(scope, v8::GetPropertyNamesArgs::default())
        else {
            return Typography::default();
        };
        let mut typography = Typography::default();
        for index in 0..names.length() {
            let Some(key_val) = names.get_index(scope, index) else {
                continue;
            };
            let Some(val) = object.get(scope, key_val).filter(|v| !v.is_undefined()) else {
                continue;
            };
            let key = key_val.to_rust_string_lossy(scope);
            apply_typography_field(scope, &mut typography, &key, val);
        }
        typography
    }
}

fn apply_typography_field(
    scope: &mut v8::PinScope,
    typography: &mut Typography,
    key: &str,
    val: v8::Local<v8::Value>,
) {
    match key {
        "fontFamily" if val.is_string() => {
            let name = val.to_rust_string_lossy(scope);
            let interned = family(&name);
            if !interned.is_empty() {
                typography.named_family = Some(interned);
            }
        }
        "fontSize" => typography.size = as_number(scope, val),
        "fontWeight" => typography.weight = as_number(scope, val),
        "textAlign" if val.is_string() => {
            typography.align = Some(match val.to_rust_string_lossy(scope).as_str() {
                "center" => TextAlign::Center,
                "end" => TextAlign::End,
                _ => TextAlign::Start,
            });
        }
        "color" => typography.color = as_color(scope, val),
        "truncate" if val.is_boolean() => typography.truncate = Some(val.is_true()),
        "tracking" => typography.tracking = as_number(scope, val),
        "lineHeight" => typography.line_height = as_number(scope, val),
        "tabular" if val.is_boolean() => typography.tabular = Some(val.is_true()),
        "family" if val.is_string() => {
            typography.family = match val.to_rust_string_lossy(scope).as_str() {
                "sans" => Some(FontFamily::Sans),
                "mono" => Some(FontFamily::Mono),
                "emoji" => Some(FontFamily::Emoji),
                _ => None,
            };
        }
        "textShadow" => typography.text_shadow = as_shadow(scope, val),
        "iconShadow" => typography.icon_shadow = as_shadow(scope, val),
        _ => {}
    }
}

fn decode_surface(scope: &mut v8::PinScope, object: v8::Local<v8::Object>, base: Visual) -> Visual {
    let mut visual = Visual {
        border: Border { ..base.border },
        transform: Transform { ..base.transform },
        ..base
    };
    let Some(names) = object.get_own_property_names(scope, v8::GetPropertyNamesArgs::default())
    else {
        return visual;
    };
    for index in 0..names.length() {
        let Some(key_val) = names.get_index(scope, index) else {
            continue;
        };
        let Some(val) = object.get(scope, key_val).filter(|v| !v.is_undefined()) else {
            continue;
        };
        let key = key_val.to_rust_string_lossy(scope);
        match key.as_str() {
            "background" => {
                if let Some(color) = as_color(scope, val) {
                    visual.background = color;
                }
            }
            "borderColor" => {
                if let Some(color) = as_color(scope, val) {
                    visual.border.color = color;
                }
            }
            "tint" => {
                if let Some(color) = as_color(scope, val) {
                    visual.tint = Some(color);
                }
            }
            "x" => {
                if let Some(n) = as_number(scope, val) {
                    visual.transform.x = n;
                }
            }
            "y" => {
                if let Some(n) = as_number(scope, val) {
                    visual.transform.y = n;
                }
            }
            "scale" => {
                if let Some(n) = as_number(scope, val) {
                    visual.transform.scale = n;
                }
            }
            "rotate" => {
                if let Some(n) = as_number(scope, val) {
                    visual.transform.rotate = n;
                }
            }
            "opacity" => {
                if let Some(n) = as_number(scope, val) {
                    visual.opacity = n;
                }
            }
            "squeeze" => visual.squeeze = val.is_true() || base.squeeze,
            _ => {}
        }
    }
    visual
}

fn as_number(scope: &mut v8::PinScope, value: v8::Local<v8::Value>) -> Option<f32> {
    value
        .is_number()
        .then(|| value.number_value(scope))
        .flatten()
        .map(|n| n as f32)
}

fn as_color(scope: &mut v8::PinScope, value: v8::Local<v8::Value>) -> Option<Color> {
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

fn as_dimension(scope: &mut v8::PinScope, value: v8::Local<v8::Value>) -> Dimension {
    match as_length(scope, value) {
        Some(Length::Pixels(pixels)) => Dimension::length(pixels),
        Some(Length::Percent(percent)) => Dimension::percent(percent),
        None => Dimension::auto(),
    }
}

fn as_bound(scope: &mut v8::PinScope, value: v8::Local<v8::Value>) -> LengthPercentageAuto {
    match as_length(scope, value) {
        Some(Length::Pixels(pixels)) => LengthPercentageAuto::length(pixels),
        Some(Length::Percent(percent)) => LengthPercentageAuto::percent(percent),
        None => LengthPercentageAuto::auto(),
    }
}

fn as_sides<const N: usize>(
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

fn as_inset(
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

fn as_shadow(scope: &mut v8::PinScope, value: v8::Local<v8::Value>) -> Option<Shadow> {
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
