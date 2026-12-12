use std::collections::HashMap;
use std::path::Path;

use adler_scene::{Color, Fit, Image, Node, Picture, Scene};

const SVG_SIZE: u32 = 256;

pub struct Toplevel<'a> {
    pub id: u32,
    pub title: &'a str,
    pub app_id: &'a str,
    pub activated: bool,
    pub minimized: bool,
    pub decorated: bool,
    pub maximized: bool,
    pub always_on_top: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    Activate(u32),
    Minimize(u32),
    ToggleMaximized(u32),
    SetAlwaysOnTop(u32, bool),
    Close(u32),
    Post(String, String),
}

#[derive(Default)]
pub(crate) struct Requests(pub(crate) Vec<Request>);

#[derive(Default)]
pub(crate) struct Images {
    loaded: HashMap<String, Option<Image>>,
}

impl Images {
    fn load(&mut self, source: &str) -> Option<Image> {
        self.loaded
            .entry(source.to_owned())
            .or_insert_with(|| match open(source) {
                Ok(image) => Some(image),
                Err(error) => {
                    eprintln!("adler: couldn't load an image: {error}");
                    None
                }
            })
            .clone()
    }

    pub(crate) fn apply(
        &mut self,
        scene: &mut Scene,
        node: Node,
        source: &str,
        fit: Fit,
        tint: Option<Color>,
    ) {
        let picture = (!source.is_empty())
            .then(|| self.load(source))
            .flatten()
            .map(|image| Picture { image, fit, tint });
        scene.set_image(node, picture);
    }
}

fn open(source: &str) -> Result<Image, adler_scene::Error> {
    if source.starts_with("<svg") {
        Image::svg(source.as_bytes(), SVG_SIZE)
    } else {
        Image::open(Path::new(source), SVG_SIZE)
    }
}

pub(crate) fn decode_request(action: &str, id: u32) -> Option<Request> {
    match action {
        "activate" => Some(Request::Activate(id)),
        "minimize" => Some(Request::Minimize(id)),
        "maximize" => Some(Request::ToggleMaximized(id)),
        "alwaysOnTop" => Some(Request::SetAlwaysOnTop(id, true)),
        "notAlwaysOnTop" => Some(Request::SetAlwaysOnTop(id, false)),
        "close" => Some(Request::Close(id)),
        _ => None,
    }
}
