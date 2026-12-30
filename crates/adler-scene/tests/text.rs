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
