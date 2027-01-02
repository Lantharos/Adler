use smallvec::smallvec;

use crate::{Error, Script};

pub struct ListedSource<'a> {
    pub kind: &'a str,
    pub id: &'a str,
    pub engine: Option<[&'a str; 3]>,
}

pub struct ListedProperty<'a> {
    pub depth: u32,
    pub kind: &'static str,
    pub key: &'a str,
    pub label: &'a str,
    pub symbol: &'a str,
    pub checked: bool,
    pub sensitive: bool,
}

pub struct ScreenOutput {
    pub id: u32,
    pub name: String,
    pub description: String,
    pub size: (u32, u32),
    pub origin: (i32, i32),
    pub main: bool,
}

impl Script {
    pub fn screen(&mut self, (width, height): (u32, u32)) -> Result<(), Error> {
        self.call("screen", |scope| {
            smallvec![
                v8::Integer::new_from_unsigned(scope, width).into(),
                v8::Integer::new_from_unsigned(scope, height).into(),
            ]
        })
    }

    pub fn outputs(&mut self, outputs: &[ScreenOutput]) -> Result<(), Error> {
        self.call("outputs", |scope| {
            let items: Vec<v8::Local<v8::Value>> = outputs
                .iter()
                .map(|output| {
                    let object = v8::Object::new(scope);
                    let fields = [
                        (
                            "id",
                            v8::Integer::new_from_unsigned(scope, output.id).into(),
                        ),
                        ("x", v8::Integer::new(scope, output.origin.0).into()),
                        ("y", v8::Integer::new(scope, output.origin.1).into()),
                        (
                            "width",
                            v8::Integer::new_from_unsigned(scope, output.size.0).into(),
                        ),
                        (
                            "height",
                            v8::Integer::new_from_unsigned(scope, output.size.1).into(),
                        ),
                        ("main", v8::Boolean::new(scope, output.main).into()),
                        (
                            "name",
                            v8::String::new(scope, &output.name).expect("short").into(),
                        ),
                        (
                            "description",
                            v8::String::new(scope, &output.description)
                                .expect("short")
                                .into(),
                        ),
                    ];
                    for (name, value) in fields {
                        let name = v8::String::new(scope, name).expect("short");
                        object.set(scope, name.into(), value);
                    }
                    object.into()
                })
                .collect();
            smallvec![v8::Array::new_with_elements(scope, &items).into()]
        })
    }

    pub fn close_requested(&mut self) -> Result<(), Error> {
        self.call("requestClose", |_| smallvec![])
    }

    pub fn displays(&mut self, on: bool) -> Result<(), Error> {
        self.call("displaysEvent", |scope| {
            smallvec![v8::Boolean::new(scope, on).into()]
        })
    }

    pub fn window_focus(&mut self, focused: bool) -> Result<(), Error> {
        self.call("windowFocusEvent", |scope| {
            smallvec![v8::Boolean::new(scope, focused).into()]
        })
    }

    pub fn window_shown(&mut self, shown: bool) -> Result<(), Error> {
        self.call("windowShownEvent", |scope| {
            smallvec![v8::Boolean::new(scope, shown).into()]
        })
    }

    pub fn workspaces(&mut self, count: u32, active: u32) -> Result<(), Error> {
        self.call("workspacesEvent", |scope| {
            smallvec![
                v8::Integer::new_from_unsigned(scope, count).into(),
                v8::Integer::new_from_unsigned(scope, active).into(),
            ]
        })
    }

    pub fn workspace_pointed(&mut self, active: u32, count: u32) -> Result<(), Error> {
        self.call("workspacePointedEvent", |scope| {
            smallvec![
                v8::Integer::new_from_unsigned(scope, active).into(),
                v8::Integer::new_from_unsigned(scope, count).into(),
            ]
        })
    }

    pub fn motion(&mut self, motion: &str) -> Result<(), Error> {
        self.call("motionEvent", |scope| {
            smallvec![v8::String::new(scope, motion).expect("short").into()]
        })
    }

    pub fn idle(&mut self, id: u32, idled: bool) -> Result<(), Error> {
        self.call("idleEvent", |scope| {
            smallvec![
                v8::Integer::new_from_unsigned(scope, id).into(),
                v8::Boolean::new(scope, idled).into(),
            ]
        })
    }

    pub fn overlap(&mut self, id: u32, windows: &[[i32; 4]]) -> Result<(), Error> {
        self.call("overlapEvent", |scope| {
            let windows: Vec<v8::Local<v8::Value>> = windows
                .iter()
                .map(|rect| {
                    let numbers: Vec<v8::Local<v8::Value>> = rect
                        .iter()
                        .map(|&number| v8::Integer::new(scope, number).into())
                        .collect();
                    v8::Array::new_with_elements(scope, &numbers).into()
                })
                .collect();
            smallvec![
                v8::Integer::new_from_unsigned(scope, id).into(),
                v8::Array::new_with_elements(scope, &windows).into(),
            ]
        })
    }

    pub fn input_sources(
        &mut self,
        sources: &[ListedSource],
        current: usize,
        properties: &[ListedProperty],
    ) -> Result<(), Error> {
        self.call("inputSourcesEvent", |scope| {
            let sources: Vec<v8::Local<v8::Value>> = sources
                .iter()
                .map(|source| {
                    let object = v8::Object::new(scope);
                    let mut fields = vec![("type", source.kind), ("id", source.id)];
                    if let Some([name, symbol, language]) = source.engine {
                        fields.extend([("name", name), ("symbol", symbol), ("language", language)]);
                    }
                    for (name, value) in fields {
                        let name = v8::String::new(scope, name).expect("short");
                        let value = v8::String::new(scope, value).expect("short");
                        object.set(scope, name.into(), value.into());
                    }
                    object.into()
                })
                .collect();
            let properties: Vec<v8::Local<v8::Value>> = properties
                .iter()
                .map(|property| {
                    let object = v8::Object::new(scope);
                    let texts = [
                        ("kind", property.kind),
                        ("key", property.key),
                        ("label", property.label),
                        ("symbol", property.symbol),
                    ];
                    for (name, value) in texts {
                        let name = v8::String::new(scope, name).expect("short");
                        let value = v8::String::new(scope, value).expect("short");
                        object.set(scope, name.into(), value.into());
                    }
                    let flags = [
                        ("checked", property.checked),
                        ("sensitive", property.sensitive),
                    ];
                    for (name, value) in flags {
                        let name = v8::String::new(scope, name).expect("short");
                        let value = v8::Boolean::new(scope, value);
                        object.set(scope, name.into(), value.into());
                    }
                    let name = v8::String::new(scope, "depth").expect("short");
                    let depth = v8::Integer::new_from_unsigned(scope, property.depth);
                    object.set(scope, name.into(), depth.into());
                    object.into()
                })
                .collect();
            smallvec![
                v8::Array::new_with_elements(scope, &sources).into(),
                v8::Integer::new_from_unsigned(scope, current as u32).into(),
                v8::Array::new_with_elements(scope, &properties).into(),
            ]
        })
    }

    pub fn launching(&mut self, app_ids: &[String]) -> Result<(), Error> {
        self.call("launching", |scope| {
            let app_ids: Vec<v8::Local<v8::Value>> = app_ids
                .iter()
                .map(|app_id| v8::String::new(scope, app_id).expect("app ids fit").into())
                .collect();
            smallvec![v8::Array::new_with_elements(scope, &app_ids).into()]
        })
    }
}
