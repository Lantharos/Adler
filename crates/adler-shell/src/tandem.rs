use adler_scene::Scene;
use serde_json::json;
use std::{collections::HashMap, os::unix::net::UnixDatagram};

pub(crate) fn reply(
    socket: UnixDatagram,
    scene: &Scene,
    title: &str,
    size: (u32, u32),
    scale: f32,
) {
    let tree = scene.accessible_tree(title, size);
    let mut parents = HashMap::new();
    let mut bytes = vec![b'['];
    for (id, node) in tree.update.nodes {
        for child in node.children() {
            parents.insert(*child, id);
        }
        if node.role() == accesskit::Role::Window {
            continue;
        }
        let Some(rect) = node.bounds() else { continue };
        let click = tree
            .actions
            .get(&id)
            .is_some_and(|&n| scene.clickable_at_center(n));
        let entry = json!({
            "id":id.0.to_string(),
            "parent":parents.get(&id).filter(|p|**p!=tree.update.focus).map(|p|p.0.to_string()),
            "text":node.label().or_else(||node.value()).unwrap_or_default().chars().take(1024).collect::<String>(),
            "role":format!("{:?}",node.role()),
            "disabled":node.is_disabled(),
            "checked":node.toggled().map(|v|v==accesskit::Toggled::True),
            "bounds":([rect.x0,rect.y0,rect.width(),rect.height()].map(|v|v*f64::from(scale))),
            "click":click
        });
        if bytes.len() > 120_000 {
            break;
        }
        if bytes.len() > 1 {
            bytes.push(b',')
        }
        serde_json::to_writer(&mut bytes, &entry).expect("writing to memory");
    }
    bytes.push(b']');
    let _ = socket.send(&bytes);
}
