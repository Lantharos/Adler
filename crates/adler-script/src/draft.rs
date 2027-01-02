//! Puts a newer version of an interface in the place of the one that shows, in development builds.

use std::path::Path;

use adler_engine::{Draft, SourceMap};
use adler_scene::Scene;
use smallvec::smallvec;

use crate::runtime::Script;
use crate::{Error, Request};

/// How many calls and channels a version can have before their numbers meet the next one's.
const CALLS: u32 = 1 << 20;

/// Where an interface's source map is, which is read once something goes wrong.
#[derive(Default)]
pub(crate) enum Origins {
    #[default]
    Unknown,
    File(&'static str),
    Read(SourceMap),
}

impl Origins {
    /// Names the files and lines someone wrote instead of the ones in the bundle.
    pub(crate) fn locate(&mut self, text: &str) -> String {
        if let Self::File(path) = self {
            *self = SourceMap::read(Path::new(path)).map_or(Self::Unknown, Self::Read);
        }
        match self {
            Self::Read(map) => map.locate(text),
            _ => text.to_owned(),
        }
    }
}

pub(crate) fn located(isolate: &mut v8::Isolate, text: &str) -> String {
    isolate
        .get_slot_mut::<Origins>()
        .expect("set at startup")
        .locate(text)
}

impl Script {
    /// Runs a version of the interface. `version` counts them, so that answers to an older one don't
    /// reach this one.
    pub fn start_draft(
        &mut self,
        script: &Path,
        version: u32,
        topics: &[(&str, &str)],
    ) -> Result<(), Error> {
        let (draft, map) = Draft::read(script)?;
        self.within(|scope, adler| {
            let key = v8::String::new(scope, "calls").expect("short");
            let calls = v8::Integer::new_from_unsigned(scope, version.wrapping_mul(CALLS));
            adler.set(scope, key.into(), calls.into());
        });
        self.isolate
            .set_slot(map.map_or(Origins::Unknown, Origins::Read));
        self.start_with(topics, |scope| draft.run(scope))
    }

    /// Takes what this script shows off the screen and lets `next` go on instead. Gives what the
    /// script wanted done as it went.
    pub fn give_way(&mut self, next: Self, scene: &mut Scene) -> Result<Vec<Request>, Error> {
        // V8 works with the isolate entered last, which is `next`'s since it was made.
        unsafe { next.isolate.exit() };
        self.call("clear", |_| smallvec![])?;
        self.apply(scene);
        for (id, node) in std::mem::take(&mut self.nodes) {
            if self.ids.contains_key(&node) {
                for gone in scene.remove(node) {
                    self.ids.remove(&gone);
                }
            }
            self.popups.remove(&id);
        }
        let last = self.take_requests();
        let mut old = std::mem::replace(self, next);
        self.frames.take_over(&mut old.frames);
        drop(old);
        unsafe { self.isolate.enter() };
        Ok(last)
    }
}
