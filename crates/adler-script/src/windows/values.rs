use std::borrow::Cow;

use crate::desktop::DIRECTIONS;

const GROUPED: usize = 7;

#[derive(Clone, PartialEq)]
pub(super) enum Value<'a> {
    Flag(bool),
    Number(Option<i64>),
    Text(Cow<'a, str>),
    Directions(u32),
    Group(Option<(&'static [&'static str], [i32; GROUPED])>),
}

impl Value<'_> {
    pub(super) fn text(value: &str) -> Value<'_> {
        Value::Text(Cow::Borrowed(value))
    }

    pub(super) fn group<const N: usize>(
        names: &'static [&'static str; N],
        numbers: Option<[i32; N]>,
    ) -> Self {
        Self::Group(numbers.map(|numbers| {
            let mut grouped = [0; GROUPED];
            grouped[..N].copy_from_slice(&numbers);
            (names.as_slice(), grouped)
        }))
    }

    pub(super) fn into_owned(self) -> Value<'static> {
        match self {
            Self::Flag(flag) => Value::Flag(flag),
            Self::Number(number) => Value::Number(number),
            Self::Text(text) => Value::Text(Cow::Owned(text.into_owned())),
            Self::Directions(bits) => Value::Directions(bits),
            Self::Group(group) => Value::Group(group),
        }
    }

    fn script_value<'s>(&self, scope: &mut v8::PinScope<'s, '_>) -> v8::Local<'s, v8::Value> {
        match self {
            Self::Flag(flag) => v8::Boolean::new(scope, *flag).into(),
            Self::Number(Some(number)) => v8::Number::new(scope, *number as f64).into(),
            Self::Text(text) => v8::String::new(scope, text)
                .expect("names are short")
                .into(),
            Self::Directions(bits) => {
                let names: Vec<v8::Local<v8::Value>> = DIRECTIONS
                    .iter()
                    .filter(|&&(_, bit)| bits & bit != 0)
                    .map(|&(name, _)| key(scope, name).into())
                    .collect();
                v8::Array::new_with_elements(scope, &names).into()
            }
            Self::Group(Some((names, numbers))) => {
                let object = v8::Object::new(scope);
                for (name, &number) in names.iter().zip(numbers) {
                    let name = key(scope, name);
                    let number = v8::Integer::new(scope, number);
                    object.set(scope, name.into(), number.into());
                }
                object.into()
            }
            Self::Number(None) | Self::Group(None) => v8::null(scope).into(),
        }
    }
}

pub(super) fn object<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    fields: &[(&'static str, Value)],
) -> v8::Local<'s, v8::Value> {
    let object = v8::Object::new(scope);
    for (name, value) in fields {
        let name = key(scope, name);
        let value = value.script_value(scope);
        object.set(scope, name.into(), value);
    }
    object.into()
}

fn key<'s>(scope: &mut v8::PinScope<'s, '_>, name: &str) -> v8::Local<'s, v8::String> {
    v8::String::new_from_utf8(scope, name.as_bytes(), v8::NewStringType::Internalized)
        .expect("short")
}
