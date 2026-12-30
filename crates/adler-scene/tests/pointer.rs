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

#[test]
fn a_view_hears_the_pointer_leave_after_the_content_under_it_was_replaced() {
    let mut scene = Scene::new(Style::default(), Visual::default());
    let root = scene.root();
    let bar = scene.add(root, sized(100.0).listening(Listen::Hover));
    let content = scene.add(bar, sized(50.0));
    let mut text = TextSystem::default();
    scene.compute(root, Some((200.0, 200.0)), &mut text);
    assert_eq!(
        scene.pointer_moved(root, 10.0, 10.0),
        [PointerEvent::Hover(bar, true)]
    );
    scene.remove(content);
    scene.add(bar, sized(50.0));
    scene.compute(root, Some((200.0, 200.0)), &mut text);
    assert_eq!(scene.refresh_pointer_target(), []);
    assert_eq!(
        scene.pointer_moved(root, 150.0, 150.0),
        [PointerEvent::Hover(bar, false)]
    );
}

#[test]
fn files_held_still_land_on_what_appears_under_them() {
    let mut scene = Scene::new(Style::default(), Visual::default());
    let root = scene.root();
    let folder = scene.add(root, sized(100.0).listening(Listen::Files));
    let mut text = TextSystem::default();
    scene.compute(root, Some((200.0, 200.0)), &mut text);
    scene.files_moved(root, 10.0, 10.0);
    scene.remove(folder);
    let opened = scene.add(root, sized(100.0).listening(Listen::Files));
    scene.compute(root, Some((200.0, 200.0)), &mut text);
    assert_eq!(
        scene.refresh_file_target(),
        [PointerEvent::FileHover(opened, true)]
    );
    assert_eq!(scene.files_dropped(), Some((opened, [10.0, 10.0])));
}
