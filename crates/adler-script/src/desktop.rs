use std::collections::HashMap;
use std::path::Path;

use adler_scene::{Color, Fit, Image, Node, Scene};

const SVG_SIZE: u32 = 256;

pub struct Toplevel<'a> {
    pub id: u32,
    pub title: &'a str,
    pub app_id: &'a str,
    pub activated: bool,
    pub minimized: bool,
    pub decorated: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    Activate(u32),
    Minimize(u32),
    ToggleMaximized(u32),
    Close(u32),
    Post(String, String),
}

#[derive(Default)]
pub(crate) struct Requests(pub(crate) Vec<Request>);

#[derive(Default)]
pub(crate) struct Images {
    loaded: HashMap<String, Option<Image>>,
    tinted: HashMap<(String, [u32; 4]), Image>,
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

    fn tinted(&mut self, source: &str, tint: Color) -> Option<Image> {
        let key = (
            source.to_owned(),
            [tint.r, tint.g, tint.b, tint.a].map(f32::to_bits),
        );
        if let Some(image) = self.tinted.get(&key) {
            return Some(image.clone());
        }
        let image = self.load(source)?.tinted(tint);
        self.tinted.insert(key, image.clone());
        Some(image)
    }

    pub(crate) fn apply(
        &mut self,
        scene: &mut Scene,
        node: Node,
        source: &str,
        fit: Fit,
        tint: Option<Color>,
    ) {
        let image = match (source.is_empty(), tint) {
            (true, _) => None,
            (false, Some(tint)) => self.tinted(source, tint),
            (false, None) => self.load(source),
        };
        scene.set_image(node, image.map(|image| (image, fit)));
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
        "close" => Some(Request::Close(id)),
        _ => None,
    }
}
