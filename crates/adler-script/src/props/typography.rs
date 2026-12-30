use adler_scene::{FontFamily, TextAlign, Truncate, Typography, family};

use super::Props;
use super::values::{as_color, as_number, as_shadow};

impl Props {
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

pub(super) fn apply_typography_field(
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
        "truncate" => {
            typography.truncate = Some(if val.is_true() {
                Truncate::End
            } else if val.is_string() && val.to_rust_string_lossy(scope) == "middle" {
                Truncate::Middle
            } else {
                Truncate::None
            });
        }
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
