use adler_scene::Scene;
use serde_json::json;
use std::os::unix::net::UnixDatagram;

pub(crate) fn reply(socket: UnixDatagram, scene: &Scene, scale: f32) {
    let mut bytes = Vec::new();
    bytes.push(b'[');
    scene.inspect(|id, parent, text, bounds, click| {
        if bytes.len() > 120_000 || text.len() > 4096 {
            return;
        }
        if bytes.len() > 1 {
            bytes.push(b',')
        }
        let node = json!({
            "id": id.to_string(),
            "parent": parent.map(|p| p.to_string()),
            "text": text,
            "bounds": bounds.map(|v| v*scale),
            "click": click
        });
        serde_json::to_writer(&mut bytes, &node).expect("writing to memory");
    });
    bytes.push(b']');
    let _ = socket.send(&bytes);
}
