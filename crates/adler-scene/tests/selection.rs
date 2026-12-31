use adler_scene::taffy::prelude::*;
use adler_scene::{Element, Listen, Node, PointerEvent, Scene, TextSpan, TextSystem, Visual};

fn column() -> Style {
    Style {
        flex_direction: FlexDirection::Column,
        ..Default::default()
    }
}

fn paragraphs(lines: [&str; 2]) -> (Scene, Node, [Node; 2]) {
    let mut scene = Scene::new(column(), Visual::default());
    let root = scene.root();
    let area = scene.add(root, Element::new(column()));
    scene.set_selectable(area, Default::default());
    let texts = lines.map(|line| {
        let text = scene.add(area, Element::new(Style::default()));
        scene.set_text(text, line);
        text
    });
    scene.compute(root, Some((400.0, 200.0)), &mut TextSystem::default());
    (scene, root, texts)
}

fn drag(scene: &mut Scene, root: Node, from: [f32; 2], to: [f32; 2]) -> Option<String> {
    scene.pointer_moved(root, from[0], from[1]);
    scene.pointer_button(true);
    scene.pointer_moved(root, to[0], to[1]);
    scene.pointer_button(false);
    scene.take_selected()
}

#[test]
fn dragging_either_way_over_paragraphs_selects_the_same_text() {
    let (mut scene, root, texts) = paragraphs(["Faster search", "Fewer clicks"]);
    let [_, y, width, height] = scene.rect(texts[1]).expect("laid out");
    let ends = [[0.0, 2.0], [width - 1.0, y + height / 2.0]];
    let whole = Some("Faster search\nFewer clicks".to_owned());
    assert_eq!(drag(&mut scene, root, ends[0], ends[1]), whole);
    assert_eq!(drag(&mut scene, root, ends[1], ends[0]), whole);
}

#[test]
fn a_second_press_selects_the_word_under_it() {
    let (mut scene, root, _) = paragraphs(["Faster search", "Fewer clicks"]);
    let start = [4.0, 6.0];
    drag(&mut scene, root, start, start);
    assert_eq!(
        drag(&mut scene, root, start, start).as_deref(),
        Some("Faster")
    );
}

#[test]
fn a_piece_of_a_text_hears_the_pointer_and_its_clicks() {
    let mut scene = Scene::new(
        Style {
            align_items: AlignItems::START,
            ..column()
        },
        Visual::default(),
    );
    let root = scene.root();
    let label = scene.add(root, Element::new(column()).listening(Listen::Click));
    let content = "Read the notes";
    let spans = [0..9, 9..content.len()].map(|range| TextSpan {
        range,
        weight: None,
        mono: false,
        italic: false,
    });
    scene.set_rich_text(label, content, spans.to_vec(), vec![None; 2]);
    scene.compute(root, Some((400.0, 100.0)), &mut TextSystem::default());
    let [_, _, width, height] = scene.rect(label).expect("laid out");
    assert_eq!(
        scene.pointer_moved(root, width - 4.0, height / 2.0),
        [PointerEvent::HoverSpan(label, Some(1))]
    );
    scene.pointer_button(true);
    assert_eq!(
        scene.pointer_button(false),
        [PointerEvent::ClickSpan(label, 1)]
    );
}
