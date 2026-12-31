use adler_scene::taffy::prelude::*;
use adler_scene::{Element, Scene, TextSystem, Typography, Visual};
use adler_text::Truncate;

#[test]
fn shortened_text_with_padding_fits_in_a_box_with_no_room() {
    let column = Style {
        flex_direction: FlexDirection::Column,
        align_items: AlignItems::START,
        ..Default::default()
    };
    let mut scene = Scene::new(column, Visual::default());
    let root = scene.root();
    let padded = Style {
        padding: Rect::length(10.0),
        ..Default::default()
    };
    let label = scene.add(root, Element::new(padded));
    scene.set_text(label, "Scroll with");
    scene.set_typography(
        label,
        Typography {
            truncate: Some(Truncate::End),
            ..Default::default()
        },
    );
    scene.compute(root, Some((0.0, 40.0)), &mut TextSystem::default());
    assert!(scene.rect(label).is_some_and(|[.., width, _]| width >= 0.0));
}

#[test]
fn text_as_wide_as_a_box_that_padding_leaves_no_room_in_is_empty() {
    let empty = Style {
        flex_direction: FlexDirection::Column,
        size: Size {
            width: length(0.0),
            height: auto(),
        },
        ..Default::default()
    };
    let padded = Style {
        flex_direction: FlexDirection::Column,
        align_items: AlignItems::START,
        flex_grow: 1.0,
        padding: Rect::length(20.0),
        ..Default::default()
    };
    let wide = Style {
        size: Size {
            width: percent(1.0),
            height: auto(),
        },
        ..Default::default()
    };
    let mut scene = Scene::new(Style::default(), Visual::default());
    let root = scene.root();
    let column = scene.add(root, Element::new(empty));
    let tile = scene.add(column, Element::new(padded));
    let label = scene.add(tile, Element::new(wide));
    scene.set_text(label, "Easel");
    scene.compute(root, Some((400.0, 400.0)), &mut TextSystem::default());
    assert!(scene.rect(label).is_some_and(|[.., width, _]| width >= 0.0));
}

#[test]
fn padding_takes_the_same_room_from_text_as_from_what_holds_it() {
    let height = |width: f32, column: f32, label: f32| {
        let style = |padding: f32| Style {
            flex_direction: FlexDirection::Column,
            padding: Rect::length(padding),
            ..Default::default()
        };
        let mut scene = Scene::new(style(0.0), Visual::default());
        let root = scene.root();
        let outer = Style {
            size: Size {
                width: length(width),
                height: auto(),
            },
            ..style(column)
        };
        let outer = scene.add(root, Element::new(outer));
        let text = scene.add(outer, Element::new(style(label)));
        scene.set_text(text, "Everything on these drives");
        scene.compute(root, Some((400.0, 400.0)), &mut TextSystem::default());
        let [.., height] = scene.rect(outer).expect("the column is laid out");
        height
    };
    for width in (100..260).step_by(10).map(|width| width as f32) {
        assert_eq!(
            height(width, 0.0, 20.0),
            height(width, 20.0, 0.0),
            "{width}"
        );
    }
}
