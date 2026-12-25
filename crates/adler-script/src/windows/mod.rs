mod icons;
mod values;

use std::collections::HashMap;
use std::path::Path;

use adler_apps::{AppChanges, AppInfo, Apps};
use adler_scene::Source;

use crate::desktop::Toplevel;
use icons::WindowIcons;
use values::Value;

type Fields<'a> = [(&'static str, Value<'a>); 27];

const PLACE: [&str; 5] = ["output", "x", "y", "width", "height"];
const AREA: [&str; 4] = ["x", "y", "width", "height"];
const INTERACTION: [&str; 7] = ["x", "y", "width", "height", "edges", "columns", "rows"];

#[derive(Default)]
pub(crate) struct Windows {
    icons: WindowIcons,
    known: HashMap<u32, Fields<'static>>,
    order: Vec<u32>,
}

pub(crate) struct Update {
    changed: Vec<Vec<(&'static str, Value<'static>)>>,
    order: Option<Vec<u32>>,
}

impl Windows {
    pub(crate) fn update(&mut self, toplevels: &[Toplevel], apps: &mut Apps) -> Option<Update> {
        self.icons.keep(toplevels);
        let mut changed = Vec::new();
        for toplevel in toplevels {
            let app = apps.info(toplevel.app_id);
            let fields = fields(toplevel, app, self.icons.of(toplevel));
            let Some(known) = self.known.get_mut(&toplevel.id) else {
                let fields = fields.map(|(name, value)| (name, value.into_owned()));
                changed.push(fields.to_vec());
                self.known.insert(toplevel.id, fields);
                continue;
            };
            let mut different = vec![("id", Value::Number(Some(toplevel.id.into())))];
            for ((name, value), (_, known)) in fields.into_iter().zip(known) {
                if value != *known {
                    *known = value.into_owned();
                    different.push((name, known.clone()));
                }
            }
            if different.len() > 1 {
                changed.push(different);
            }
        }
        let order: Vec<u32> = toplevels.iter().map(|toplevel| toplevel.id).collect();
        let reordered = order != self.order;
        if reordered {
            self.known.retain(|id, _| order.contains(id));
            self.order.clone_from(&order);
        }
        (reordered || !changed.is_empty()).then_some(Update {
            changed,
            order: reordered.then_some(order),
        })
    }

    pub(crate) fn invalidate(&mut self, changes: &AppChanges) -> bool {
        self.icons.invalidate(changes)
    }

    pub(crate) fn source(&self, source: &str) -> Option<Source> {
        self.icons.source(source)
    }
}

impl Update {
    pub(crate) fn script_values<'s>(
        &self,
        scope: &mut v8::PinScope<'s, '_>,
    ) -> [v8::Local<'s, v8::Value>; 2] {
        let changed: Vec<v8::Local<v8::Value>> = self
            .changed
            .iter()
            .map(|fields| values::object(scope, fields))
            .collect();
        let changed = v8::Array::new_with_elements(scope, &changed).into();
        let order = match &self.order {
            Some(order) => {
                let ids: Vec<v8::Local<v8::Value>> = order
                    .iter()
                    .map(|&id| v8::Integer::new_from_unsigned(scope, id).into())
                    .collect();
                v8::Array::new_with_elements(scope, &ids).into()
            }
            None => v8::null(scope).into(),
        };
        [changed, order]
    }
}

fn fields<'a>(toplevel: &Toplevel<'a>, app: &'a AppInfo, window_icon: String) -> Fields<'a> {
    let icon = app.icon.as_deref().and_then(Path::to_str);
    let place = toplevel
        .place
        .map(|(output, [x, y, width, height])| [output as i32, x, y, width, height]);
    [
        ("id", Value::Number(Some(toplevel.id.into()))),
        ("identifier", Value::text(toplevel.identifier)),
        ("title", Value::text(toplevel.title)),
        ("appId", Value::text(toplevel.app_id)),
        ("name", Value::text(&app.name)),
        ("icon", Value::text(icon.unwrap_or_default())),
        ("windowIcon", Value::Text(window_icon.into())),
        ("activated", Value::Flag(toplevel.activated)),
        ("minimized", Value::Flag(toplevel.minimized)),
        ("decorated", Value::Flag(toplevel.decorated)),
        ("maximized", Value::Flag(toplevel.maximized)),
        ("alwaysOnTop", Value::Flag(toplevel.always_on_top)),
        ("urgent", Value::Flag(toplevel.urgent)),
        ("x11", Value::Flag(toplevel.x11)),
        ("enlarged", Value::Flag(toplevel.enlarged)),
        ("fullscreen", Value::Flag(toplevel.fullscreen)),
        ("game", Value::Flag(toplevel.game)),
        ("notResponding", Value::Flag(toplevel.not_responding)),
        ("sticky", Value::Flag(toplevel.sticky)),
        ("tileable", Value::Flag(toplevel.tileable)),
        (
            "output",
            Value::Number(Some(toplevel.output.map_or(-1, i64::from))),
        ),
        (
            "workspace",
            Value::Number(toplevel.workspace.map(i64::from)),
        ),
        ("pid", Value::Number(toplevel.pid.map(i64::from))),
        ("displays", Value::Directions(toplevel.displays)),
        ("place", Value::group(&PLACE, place)),
        ("workArea", Value::group(&AREA, toplevel.work_area)),
        (
            "interaction",
            Value::group(&INTERACTION, toplevel.interaction),
        ),
    ]
}
