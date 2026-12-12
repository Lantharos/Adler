use adler_scene::taffy::prelude::*;
use adler_scene::{Scene, Visual};
use adler_script::{Script, ScriptKey, Toplevel, ToplevelRequest};

use crate::apps::{AppInfo, Apps};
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
    let mut apps = Apps::default();
    App::new(options, scene)?.run(|scene, window, event| {
        let handled = match event {
            Event::Toplevels => {
                let toplevels = window.toplevels();
                let infos: Vec<AppInfo> = toplevels
                    .iter()
                    .map(|toplevel| apps.info(&toplevel.app_id).clone())
                    .collect();
                let listed: Vec<Toplevel> = toplevels
                    .iter()
                    .zip(&infos)
                    .map(|(toplevel, info)| Toplevel {
                        id: toplevel.id,
                        title: &toplevel.title,
                        app_id: &toplevel.app_id,
                        name: &info.name,
                        icon: info.icon.as_deref(),
                        activated: toplevel.activated,
                        minimized: toplevel.minimized,
                    })
                    .collect();
                script.toplevels(&listed)
            }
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
        for request in script.take_requests() {
            match request {
                ToplevelRequest::Activate(id) => window.activate_toplevel(id),
                ToplevelRequest::Minimize(id) => window.minimize_toplevel(id),
                ToplevelRequest::Close(id) => window.close_toplevel(id),
            }
        }
        script.apply(scene);
    })?;
    failure.map_or(Ok(()), Err)
}
