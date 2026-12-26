use adler_scene::taffy::prelude::*;
use adler_scene::{Element, Listen, Node, PointerEvent, Scene, TextSystem, Visual};

fn sized(size: f32) -> Element {
    Element::new(Style {
        size: Size::from_length(size),
        ..Default::default()
    })
}

fn click(child: Element) -> (Node, Vec<PointerEvent>) {
    let mut scene = Scene::new(Style::default(), Visual::default());
    let root = scene.root();
    let button = scene.add(root, sized(100.0).listening(Listen::Click));
    scene.add(button, child);
    scene.compute(root, Some((100.0, 100.0)), &mut TextSystem::default());
    scene.pointer_moved(root, 10.0, 10.0);
    let mut events = scene.pointer_button(true);
    events.extend(scene.pointer_button(false));
    (button, events)
}

#[test]
fn a_child_that_only_changes_on_hover_leaves_the_click_to_its_parent() {
    let (button, events) = click(sized(50.0).hover(Visual::default()));
    assert_eq!(events, [PointerEvent::Click(button)]);
}

#[test]
fn a_press_on_a_slider_inside_a_button_stays_with_the_slider() {
    let (_, events) = click(sized(50.0).listening(Listen::Drag));
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, PointerEvent::Click(_)))
    );
}
