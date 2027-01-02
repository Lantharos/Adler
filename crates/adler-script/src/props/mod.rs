use adler_scene::taffy::prelude::*;
use adler_scene::taffy::{Overflow, Point};
use std::time::Duration;

use adler_scene::{GlassScheme, MorphEdge, Motion, Spring, Typography, Variants, Visual};

mod rich;
mod surface;
mod typography;
mod values;

pub(crate) use rich::RichText;
use surface::decode_surface;
use typography::apply_typography_field;
pub(crate) use values::parse_color;
use values::{
    align, as_bound, as_color, as_dimension, as_inset, as_jump, as_number, as_shadow, as_sides,
    justify, length, margin,
};

const MAX_DELAY_MS: f32 = 3_600_000.0;

pub(crate) struct Props {
    pub(crate) layout: Style,
    pub(crate) visual: Visual,
    pub(crate) variants: Variants,
    pub(crate) motion: Motion,
    pub(crate) typography: Typography,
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
                "basis" => props.layout.flex_basis = as_dimension(scope, val),
                "self" => {
                    if val.is_string() {
                        props.layout.align_self = align(&val.to_rust_string_lossy(scope)).into();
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
                "round" => props.visual.round = val.is_true(),
                "glass" => props.visual.glass = val.is_true(),
                "glassShade" => props.visual.glass_shade = as_number(scope, val),
                "backgroundFade" => {
                    use adler_scene::Side;
                    props.visual.background_fade = match val.to_rust_string_lossy(scope).as_str() {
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
                "transitionKey" => {
                    props.motion.transition_key = val.uint32_value(scope).unwrap_or_default();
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
                "jump" => props.motion.jump = as_jump(scope, val),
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
}
