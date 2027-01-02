use std::path::Path;
use std::thread::sleep;
use std::time::Duration;

use adler_scene::taffy::prelude::*;
use adler_scene::taffy::{Overflow, Point};
use adler_scene::{
    Color, DisplayList, Element, Fit, Node, Picture, Pictures, Scene, Source, TextSystem,
    Typography, Variants, Visual,
};
use adler_text::GlyphAtlas;

const SIZE: (f32, f32) = (400.0, 100.0);
const SCALE: f32 = 1.0;
const LETTERS: &str = "abcdefghijklmnopqrstuvwxyz";

struct Page {
    scene: Scene,
    fonts: TextSystem,
    atlas: GlyphAtlas,
    pictures: Pictures,
}

impl Page {
    fn new(atlas: u32) -> Self {
        let scene = Scene::new(
            Style {
                size: Size::from_percent(1.0, 1.0),
                flex_direction: FlexDirection::Column,
                overflow: Point {
                    x: Overflow::Hidden,
                    y: Overflow::Hidden,
                },
                ..Default::default()
            },
            Visual::default(),
        );
        Self {
            scene,
            fonts: TextSystem::default(),
            atlas: GlyphAtlas::new(atlas),
            pictures: Pictures::new().unwrap(),
        }
    }

    fn label(&mut self, content: &str) -> Node {
        let root = self.scene.root();
        let label = self.scene.add(root, Element::new(Style::default()));
        self.scene.set_text(label, content);
        label
    }

    fn paint(&mut self) -> DisplayList {
        let root = self.scene.root();
        self.scene.compute(root, Some(SIZE), &mut self.fonts);
        self.scene
            .paint(root, SCALE, &mut self.atlas, &mut self.pictures)
    }

    fn reset_the_atlas(&mut self, label: Node, mut check: impl FnMut(&mut Self, DisplayList)) {
        for step in 0.. {
            if self.atlas.epoch() > 2 {
                break;
            }
            self.scene.set_typography(
                label,
                Typography {
                    size: Some(10.0 + (step % 16) as f32 * 0.25),
                    ..Typography::default()
                },
            );
            let list = self.paint();
            check(self, list);
        }
    }

    fn settle(&mut self) -> DisplayList {
        loop {
            let list = self.paint();
            if !self.scene.animating(self.scene.root()) {
                return list;
            }
            sleep(Duration::from_millis(16));
        }
    }
}

fn starting_clear() -> Variants {
    Variants {
        starting: Some(Visual {
            opacity: 0.0,
            ..Visual::default()
        }),
        ..Variants::default()
    }
}

#[test]
fn text_is_whole_in_every_frame_that_resets_the_atlas() {
    let mut page = Page::new(128);
    let label = page.label(LETTERS);
    page.reset_the_atlas(label, |_, list| {
        assert_eq!(list.glyphs.len(), LETTERS.len());
    });
}

#[test]
fn settled_elements_stay_put_when_the_atlas_is_reset() {
    let mut page = Page::new(128);
    let label = page.label(LETTERS);
    page.scene.set_states(label, starting_clear());
    page.settle();
    page.reset_the_atlas(label, |page, _| {
        assert!(!page.scene.animating(page.scene.root()));
    });
}

#[test]
fn text_that_shrinks_as_the_atlas_is_reset_clears_its_old_place() {
    let mut page = Page::new(128);
    let changing = page.label("");
    let filler = page.label(LETTERS);
    let mut long = false;
    let mut reach = 0;
    page.reset_the_atlas(filler, |page, _| {
        long = !long;
        page.scene
            .set_text(changing, if long { LETTERS } else { "a" });
        let list = page.paint();
        let right = list.damage.iter().map(|region| region.x1).max();
        if long {
            reach = right.unwrap_or_default();
        }
        assert_eq!(right, Some(reach));
    });
}

#[test]
fn content_outside_the_clip_waits_without_being_painted() {
    let mut page = Page::new(512);
    let spacer = page.label("");
    let tall = |height| Style {
        size: Size {
            width: auto(),
            height: length(height),
        },
        flex_shrink: 0.0,
        ..Default::default()
    };
    page.scene.set_layout(spacer, tall(300.0));
    let label = page.label("Below");
    page.scene.set_visual(
        label,
        Visual {
            background: Color::hex(0xffffff),
            ..Visual::default()
        },
    );
    page.scene.set_states(label, starting_clear());
    let hidden = page.settle();
    assert!(hidden.glyphs.is_empty() && hidden.quads.is_empty());
    page.scene.set_layout(spacer, tall(20.0));
    let shown = page.paint();
    assert_eq!(shown.glyphs.len(), "Below".len());
    assert!(!page.scene.animating(page.scene.root()));
}

#[test]
fn pictures_are_held_at_the_size_they_are_shown() {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join("wide.png");
    image::RgbaImage::from_pixel(512, 256, image::Rgba([200, 40, 40, 255]))
        .save(&path)
        .unwrap();
    let mut page = Page::new(128);
    let root = page.scene.root();
    let node = page.scene.add(root, Element::new(Style::default()));
    page.scene.set_image(
        node,
        Some(Picture {
            source: Source::Stored(path.to_str().unwrap().into()),
            fit: Fit::Cover,
            tint: None,
            pixelated: false,
        }),
    );
    for (side, expected) in [(45.0, [90, 45]), (50.0, [113, 57]), (300.0, [512, 256])] {
        let layout = Style {
            size: Size::from_length(side),
            flex_shrink: 0.0,
            ..Default::default()
        };
        page.scene.set_layout(node, layout);
        let held = (0..400).any(|_| {
            page.scene.pictures_ready(&mut page.pictures);
            let list = page.paint();
            let held = list.textures.first().map(|held| [held.width, held.height]);
            sleep(Duration::from_millis(5));
            held == Some(expected)
        });
        assert!(held, "never {expected:?} at {side}");
    }
}

#[test]
fn glass_blurs_what_is_behind_it_only_while_it_can_be_seen() {
    let mut page = Page::new(128);
    let label = page.label("Clock");
    let mut areas = |opacity| {
        let visual = Visual {
            glass: true,
            opacity,
            ..Visual::default()
        };
        page.scene.set_visual(label, visual);
        page.settle().glass.len()
    };
    assert_eq!(areas(1.0), 1);
    assert_eq!(areas(0.0), 0);
}

#[test]
fn glass_is_solid_where_nothing_blurs_behind_it() {
    let mut page = Page::new(128);
    let label = page.label("Clock");
    let visual = Visual {
        glass: true,
        background: Color::hex(0).with_alpha(0.5),
        ..Visual::default()
    };
    page.scene.set_visual(label, visual);
    assert_eq!(page.settle().quads[0].color[3], 0.5);
    page.scene.set_blurs(false);
    assert_eq!(page.settle().quads[0].color[3], 1.0);
}
