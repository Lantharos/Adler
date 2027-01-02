//! What makes working on an interface pleasant, in development builds only.

mod source_map;

use std::io;
use std::path::Path;

use v8::script_compiler::{self, CompileOptions, NoCacheReason, Source};

pub use source_map::SourceMap;

/// What stack traces call the bundled script, which a [`SourceMap`] then replaces.
pub(crate) const NAME: &str = "adler:interface";

/// An interface someone is working on, as its bundler left it.
pub struct Draft(String);

impl Draft {
    /// Reads a bundled script, and the source map beside it.
    pub fn read(script: &Path) -> io::Result<(Self, Option<SourceMap>)> {
        let source = std::fs::read_to_string(script)?;
        Ok((
            Self(source),
            SourceMap::read(&script.with_extension("js.map")),
        ))
    }

    pub fn run<'s>(&self, scope: &mut v8::PinScope<'s, '_>) -> Option<v8::Local<'s, v8::Value>> {
        let text = v8::String::new(scope, &self.0)?;
        let origin = origin(scope);
        let mut source = Source::new(text, Some(&origin));
        script_compiler::compile(
            scope,
            &mut source,
            CompileOptions::NoCompileOptions,
            NoCacheReason::NoReason,
        )?
        .run(scope)
    }
}

pub(crate) fn origin<'s>(scope: &mut v8::PinScope<'s, '_>) -> v8::ScriptOrigin<'s> {
    let name = v8::String::new(scope, NAME).expect("short").into();
    v8::ScriptOrigin::new(scope, name, 0, 0, false, 0, None, false, false, false, None)
}
