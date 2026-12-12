use adler_scene::taffy::prelude::*;
use adler_scene::{Scene, Visual};
use adler_script::{Script, ScriptKey};

use crate::{App, AppOptions, Error, Event};

pub fn run_script(options: AppOptions, source: &str) -> Result<(), Error> {
    let mut scene = Scene::new(
        Style {
            size: Size {
                width: percent(1.0),
                height: percent(1.0),
            },
            flex_direction: FlexDirection::Column,
            ..Default::default()
        },
        Visual::default(),
    );
    let mut script = Script::new(source)?;
    script.apply(&mut scene);
    let mut failure = None;
    App::new(options, scene)?.run(|scene, event| {
        let handled = match event {
            Event::Click(node) => script.click(node),
            Event::Key(key) => script.key(ScriptKey {
                name: key.keysym.name().unwrap_or_default(),
                text: key.text,
                shift: key.modifiers.shift,
                ctrl: key.modifiers.ctrl,
                alt: key.modifiers.alt,
                logo: key.modifiers.logo,
            }),
        };
        if let Err(error) = handled {
            failure.get_or_insert(error);
        }
        script.apply(scene);
    })?;
    failure.map_or(Ok(()), Err)
}
