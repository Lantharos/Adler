use std::collections::HashMap;
use std::path::Path;

use adler_scene::{Fit, Image, Scene};

const SVG_SIZE: u32 = 256;

pub struct Toplevel<'a> {
    pub id: u32,
    pub title: &'a str,
    pub app_id: &'a str,
    pub name: &'a str,
    pub icon: Option<&'a Path>,
    pub activated: bool,
    pub minimized: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToplevelRequest {
    Activate(u32),
    Minimize(u32),
    Close(u32),
}

#[derive(Default)]
pub(crate) struct Requests(pub(crate) Vec<ToplevelRequest>);

#[derive(Default)]
pub(crate) struct Images(HashMap<String, Option<Image>>);

impl Images {
    pub(crate) fn load(&mut self, source: &str) -> Option<Image> {
        self.0
            .entry(source.to_owned())
            .or_insert_with(|| match Image::open(Path::new(source), SVG_SIZE) {
                Ok(image) => Some(image),
                Err(error) => {
                    eprintln!("adler: couldn't load {source}: {error}");
                    None
                }
            })
            .clone()
    }

    pub(crate) fn apply(
        &mut self,
        scene: &mut Scene,
        node: adler_scene::Node,
        source: &str,
        fit: Fit,
    ) {
        let image = (!source.is_empty()).then(|| self.load(source)).flatten();
        scene.set_image(node, image.map(|image| (image, fit)));
    }
}

pub(crate) fn decode_request(action: &str, id: u32) -> Option<ToplevelRequest> {
    match action {
        "activate" => Some(ToplevelRequest::Activate(id)),
        "minimize" => Some(ToplevelRequest::Minimize(id)),
        "close" => Some(ToplevelRequest::Close(id)),
        _ => None,
    }
}
