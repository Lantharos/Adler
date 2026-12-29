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

fn hold(child: Element) -> (Node, Node, Option<PointerEvent>, Vec<PointerEvent>) {
    let mut scene = Scene::new(Style::default(), Visual::default());
    let root = scene.root();
    let panel = scene.add(root, sized(100.0).listening(Listen::Menu));
    let child = scene.add(panel, child);
    scene.compute(root, Some((100.0, 100.0)), &mut TextSystem::default());
    scene.pointer_moved(root, 10.0, 10.0);
    scene.pointer_button(true);
    let menu = scene.hold_menu();
    scene.release_press();
    (panel, child, menu, scene.pointer_button(false))
}

#[test]
fn holding_a_button_opens_the_menu_around_it_and_does_not_click() {
    let (panel, _, menu, released) = hold(sized(50.0).listening(Listen::Click));
    assert_eq!(menu, Some(PointerEvent::Menu(panel, [10.0, 10.0])));
    assert_eq!(released, []);
}

#[test]
fn holding_a_slider_leaves_the_menu_around_it_closed() {
    let (_, slider, menu, released) = hold(sized(50.0).listening(Listen::Drag));
    assert_eq!(menu, None);
    assert_eq!(released, [PointerEvent::DragEnd(slider, [0.0; 2])]);
}
