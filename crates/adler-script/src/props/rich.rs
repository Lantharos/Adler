use adler_scene::{Color, TextSpan};

use super::values::{as_color, as_number};

/// A text put together from spans.
#[derive(Default)]
pub(crate) struct RichText {
    pub(crate) content: String,
    pub(crate) spans: Vec<TextSpan>,
    pub(crate) colors: Vec<Option<Color>>,
}

impl RichText {
    pub(crate) fn decode<'s>(
        scope: &mut v8::PinScope<'s, '_>,
        value: v8::Local<'s, v8::Value>,
    ) -> Self {
        let mut rich = Self::default();
        let Ok(list) = v8::Local::<v8::Array>::try_from(value) else {
            return rich;
        };
        for index in 0..list.length() {
            let Some(span) = list
                .get_index(scope, index)
                .and_then(|span| span.to_object(scope))
            else {
                continue;
            };
            let mut field = |name: &str| {
                let key = v8::String::new(scope, name).expect("short");
                span.get(scope, key.into())
                    .unwrap_or_else(|| v8::undefined(scope).into())
            };
            let [text, weight, color, mono, italic] =
                ["text", "weight", "color", "mono", "italic"].map(&mut field);
            let start = rich.content.len();
            rich.content.push_str(&text.to_rust_string_lossy(scope));
            rich.spans.push(TextSpan {
                range: start..rich.content.len(),
                weight: as_number(scope, weight),
                mono: mono.is_true(),
                italic: italic.is_true(),
            });
            rich.colors.push(as_color(scope, color));
        }
        rich
    }
}
