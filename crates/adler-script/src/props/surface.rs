use adler_scene::{Border, Transform, Visual};

use super::values::{as_color, as_number};

pub(super) fn decode_surface(
    scope: &mut v8::PinScope,
    object: v8::Local<v8::Object>,
    base: Visual,
) -> Visual {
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
