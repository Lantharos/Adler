use smallvec::{SmallVec, smallvec};

use crate::{Error, Script};

impl Script {
    pub fn shortcut(
        &mut self,
        id: u32,
        phase: &str,
        output: Option<&str>,
        serial: u32,
    ) -> Result<(), Error> {
        self.call("shortcutEvent", |scope| {
            let output = match output {
                Some(name) => v8::String::new(scope, name).expect("short").into(),
                None => v8::undefined(scope).into(),
            };
            smallvec![
                v8::Integer::new_from_unsigned(scope, id).into(),
                v8::String::new(scope, phase).expect("short").into(),
                output,
                v8::Integer::new_from_unsigned(scope, serial).into(),
            ]
        })
    }

    pub fn lock_keys(&mut self, caps_lock: bool, num_lock: bool) -> Result<(), Error> {
        self.call("lockKeys", |scope| {
            smallvec![
                v8::Boolean::new(scope, caps_lock).into(),
                v8::Boolean::new(scope, num_lock).into(),
            ]
        })
    }

    pub fn swipe(
        &mut self,
        id: u32,
        phase: &str,
        progress: f32,
        velocity: f32,
    ) -> Result<(), Error> {
        self.call("swipeEvent", |scope| {
            smallvec![
                v8::Integer::new_from_unsigned(scope, id).into(),
                v8::String::new(scope, phase).expect("short").into(),
                v8::Number::new(scope, f64::from(progress)).into(),
                v8::Number::new(scope, f64::from(velocity)).into(),
            ]
        })
    }

    pub fn input_mode(
        &mut self,
        touch: bool,
        tablet: bool,
        keyboard: bool,
        pen: bool,
    ) -> Result<(), Error> {
        self.call("inputModeEvent", |scope| {
            [touch, tablet, keyboard, pen]
                .iter()
                .map(|&on| v8::Boolean::new(scope, on).into())
                .collect()
        })
    }

    pub fn modifiers(&mut self, held: [bool; 4]) -> Result<(), Error> {
        self.call("modifiersEvent", |scope| {
            held.iter()
                .map(|&held| v8::Boolean::new(scope, held).into())
                .collect()
        })
    }

    pub fn pasted(&mut self, id: u32, mime: &str, text: &str) -> Result<(), Error> {
        self.call("pasted", |scope| {
            smallvec![
                v8::Integer::new_from_unsigned(scope, id).into(),
                v8::String::new(scope, mime)
                    .expect("clipboard type fits")
                    .into(),
                v8::String::new(scope, text)
                    .expect("clipboard data is bounded")
                    .into(),
            ]
        })
    }

    pub fn selected(&mut self, text: &str) -> Result<(), Error> {
        self.call("selected", |scope| {
            smallvec![
                v8::String::new(scope, text)
                    .expect("a selection fits in a string")
                    .into()
            ]
        })
    }

    pub fn composed(
        &mut self,
        [before, after]: [usize; 2],
        commit: &str,
        preedit: &str,
        marked: Option<std::ops::Range<usize>>,
    ) -> Result<(), Error> {
        self.call("composed", |scope| {
            let mut arguments: SmallVec<[v8::Local<v8::Value>; 8]> = smallvec![
                v8::Integer::new_from_unsigned(scope, before as u32).into(),
                v8::Integer::new_from_unsigned(scope, after as u32).into(),
                v8::String::new(scope, commit)
                    .expect("typed text fits")
                    .into(),
                v8::String::new(scope, preedit)
                    .expect("typed text fits")
                    .into(),
            ];
            if let Some(marked) = marked {
                arguments.push(v8::Integer::new_from_unsigned(scope, marked.start as u32).into());
                arguments.push(v8::Integer::new_from_unsigned(scope, marked.end as u32).into());
            }
            arguments
        })
    }
}
