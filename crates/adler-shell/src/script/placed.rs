use adler_scene::Node;
use adler_script::{EditedText, Script};
use adler_wayland::{SurfaceId, TextField};

use crate::App;

pub(super) fn place(app: &mut App, script: &Script) {
    let represented: Vec<(SurfaceId, Node, u32)> = script
        .represented()
        .filter_map(|(node, id)| {
            let root = app.scene().root_of(node);
            Some((app.surface_of(root)?, node, id))
        })
        .collect();
    app.placed
        .retain(|id, _| represented.iter().any(|&(_, _, shown)| shown == *id));
    for (surface, node, id) in represented {
        let Some(rect) = app.scene().rect(node) else {
            continue;
        };
        let rect = rounded(rect);
        if app.placed.insert(id, (surface, rect)) != Some((surface, rect)) {
            app.window().place_toplevel(id, surface, rect);
        }
    }
}

/// Keeps input methods up to date with the field that has the keyboard and where its caret is.
pub(super) fn place_text(app: &mut App, script: &Script, edited: Option<&EditedText>) {
    let field = edited.and_then(|edited| {
        let node = script.node(edited.node)?;
        let root = app.scene().root_of(node);
        Some(TextField {
            surface: app.surface_of(root)?,
            place: rounded(app.scene().caret_rect(node)?),
            text: edited.text.clone(),
            caret: edited.caret,
            anchor: edited.anchor,
            secret: edited.secret,
        })
    });
    app.window_mut().set_text_field(field);
}

/// Lets screen readers read the field that has the keyboard, if its texts are the interface's own.
pub(super) fn tell_field(app: &mut App, script: &Script, edited: Option<&EditedText>) {
    let edited = edited.filter(|edited| !edited.secret);
    let read = edited.and_then(|edited| Some((script.node(edited.node)?, edited.read())));
    app.scene().set_field(read);
}

fn rounded(rect: [f32; 4]) -> [i32; 4] {
    rect.map(|value| value.round() as i32)
}
