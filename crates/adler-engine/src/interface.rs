use std::fmt::Write;
use std::fs;
use std::path::Path;

use v8::script_compiler::{self, CachedData, CompileOptions, NoCacheReason, Source};

/// A bundled script and the code V8 made of it while the program was built.
#[derive(Clone, Copy)]
pub struct Interface {
    pub source: &'static str,
    pub code: &'static [u8],
    /// Where its source map is, in builds to work on the interface with.
    pub map: Option<&'static str>,
}

/// Includes `<name>.js` and `<name>.code` from the folder a build script
/// wrote them to with [`compile`](crate::compile).
#[macro_export]
macro_rules! interface {
    ($name:literal) => {
        $crate::Interface {
            source: include_str!(concat!(env!("OUT_DIR"), "/", $name, ".js")),
            code: include_bytes!(concat!(env!("OUT_DIR"), "/", $name, ".code")),
            map: None,
        }
    };
}

/// Compiles `<name>.js` in a folder to `<name>.code` beside it, and leaves
/// the script in ASCII, which V8 reads from the program without a copy.
pub fn compile(folder: impl AsRef<Path>, name: &str) {
    crate::start(crate::Workers::PerCore);
    let script = folder.as_ref().join(name).with_extension("js");
    let source = ascii(&fs::read_to_string(&script).expect("a bundled script"));
    let code = make_code(&source);
    assert!(accepts(&source, &code), "V8 refuses the code it just made");
    fs::write(script.with_extension("code"), code).expect("room for the code");
    fs::write(script, source).expect("room for the script");
}

fn ascii(source: &str) -> String {
    let mut written = String::with_capacity(source.len());
    for character in source.chars() {
        if character.is_ascii() {
            written.push(character);
            continue;
        }
        for unit in character.encode_utf16(&mut [0; 2]) {
            write!(written, "\\u{unit:04x}").expect("strings grow");
        }
    }
    written
}

fn make_code(source: &str) -> Vec<u8> {
    let isolate = &mut v8::Isolate::new(v8::CreateParams::default());
    v8::scope!(let scope, isolate);
    let context = v8::Context::new(scope, v8::ContextOptions::default());
    let scope = &mut v8::ContextScope::new(scope, context);
    let text = v8::String::new(scope, source).expect("a script V8 can hold");
    v8::Script::compile(scope, text, None)
        .and_then(|script| script.get_unbound_script(scope).create_code_cache())
        .expect("a valid script")
        .to_vec()
}

fn accepts(source: &str, code: &[u8]) -> bool {
    let isolate = &mut v8::Isolate::new(v8::CreateParams::default());
    v8::scope!(let scope, isolate);
    let context = v8::Context::new(scope, v8::ContextOptions::default());
    let scope = &mut v8::ContextScope::new(scope, context);
    let text = v8::String::new(scope, source).expect("a script V8 can hold");
    let mut source = Source::new_with_cached_data(text, None, CachedData::new(code));
    script_compiler::compile_unbound_script(
        scope,
        &mut source,
        CompileOptions::ConsumeCodeCache,
        NoCacheReason::NoReason,
    )
    .is_some_and(|_| !refused(&source))
}

fn refused(source: &Source) -> bool {
    source.get_cached_data().is_some_and(CachedData::rejected)
}

impl Interface {
    pub fn run<'s>(&self, scope: &mut v8::PinScope<'s, '_>) -> Option<v8::Local<'s, v8::Value>> {
        assert!(self.source.is_ascii(), "a script `compile` has written");
        let text = v8::String::new_external_onebyte_static(scope, self.source.as_bytes())?;
        #[cfg(debug_assertions)]
        let origin = Some(crate::draft::origin(scope));
        #[cfg(not(debug_assertions))]
        let origin = None;
        let code = CachedData::new(self.code);
        let mut source = Source::new_with_cached_data(text, origin.as_ref(), code);
        let script = script_compiler::compile(
            scope,
            &mut source,
            CompileOptions::ConsumeCodeCache,
            NoCacheReason::NoReason,
        )?;
        if refused(&source) {
            eprintln!("adler: V8 refused the code built into the program and compiled it again");
        }
        script.run(scope)
    }
}

#[cfg(test)]
mod tests {
    use super::{accepts, ascii, make_code};

    #[test]
    fn keeps_text_when_a_script_becomes_ascii() {
        let written = ascii(r#"const е = {é: "👍 ✓"}; е.é"#);
        assert_eq!(
            written,
            r#"const \u0435 = {\u00e9: "\ud83d\udc4d \u2713"}; \u0435.\u00e9"#
        );
        crate::start(crate::Workers::PerCore);
        assert!(accepts(&written, &make_code(&written)));
    }
}
