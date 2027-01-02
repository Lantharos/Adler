use adler_scene::taffy::prelude::*;
use adler_scene::{
    Button, Dragged, Element, Listen, Node, Pictures, PointerAction, PointerEvent, Scene,
    TextSystem, Transform, Visual,
};
use adler_text::GlyphAtlas;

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
    scene.drop_moved(root, [10.0, 10.0], &[Dragged::Files]);
    scene.remove(folder);
    let opened = scene.add(root, sized(100.0).listening(Listen::Files));
    scene.compute(root, Some((200.0, 200.0)), &mut text);
    assert_eq!(
        scene.refresh_drop_target(),
        [PointerEvent::FileHover(opened, true)]
    );
    assert_eq!(scene.dropped(), Some((opened, [10.0, 10.0])));
}

#[test]
fn a_scrolled_view_is_where_it_is_shown() {
    let mut scene = Scene::new(Style::default(), Visual::default());
    let root = scene.root();
    let scrolled = Visual {
        transform: Transform {
            y: -60.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let content = scene.add(root, sized(200.0).visual(scrolled));
    let row = scene.add(content, sized(100.0).listening(Listen::Menu));
    let mut text = TextSystem::default();
    scene.compute(root, Some((200.0, 200.0)), &mut text);
    scene.paint(
        root,
        1.0,
        &mut GlyphAtlas::new(64),
        &mut Pictures::new().unwrap(),
    );
    assert_eq!(scene.rect(row), Some([0.0, -60.0, 100.0, 100.0]));
    scene.pointer_moved(root, 10.0, 25.0);
    assert_eq!(
        scene.pointer_menu(),
        Some(PointerEvent::Menu(row, [10.0, 85.0]))
    );
}

#[test]
fn a_sideways_view_leaves_scrolling_down_to_the_page_around_it() {
    let mut scene = Scene::new(Style::default(), Visual::default());
    let root = scene.root();
    let page = scene.add(root, sized(100.0).listening(Listen::Scroll));
    let strip = scene.add(
        page,
        sized(50.0)
            .listening(Listen::Scroll)
            .listening(Listen::Sideways),
    );
    scene.compute(root, Some((100.0, 100.0)), &mut TextSystem::default());
    scene.pointer_moved(root, 10.0, 10.0);
    assert_eq!(
        scene.pointer_scroll([1.0, 30.0], false),
        Some(PointerEvent::Scroll(page, [1.0, 30.0], false))
    );
    assert_eq!(
        scene.pointer_scroll([30.0, 1.0], false),
        Some(PointerEvent::Scroll(strip, [30.0, 1.0], false))
    );
}

#[test]
fn a_list_inside_a_sideways_view_leaves_it_to_move_sideways() {
    let mut scene = Scene::new(Style::default(), Visual::default());
    let root = scene.root();
    let strip = scene.add(
        root,
        sized(100.0)
            .listening(Listen::Scroll)
            .listening(Listen::Sideways),
    );
    let list = scene.add(strip, sized(50.0).listening(Listen::Scroll));
    scene.compute(root, Some((100.0, 100.0)), &mut TextSystem::default());
    scene.pointer_moved(root, 10.0, 10.0);
    assert_eq!(
        scene.pointer_scroll([1.0, 30.0], false),
        Some(PointerEvent::Scroll(list, [1.0, 30.0], false))
    );
    assert_eq!(
        scene.pointer_scroll([30.0, 1.0], false),
        Some(PointerEvent::Scroll(strip, [30.0, 1.0], false))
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

#[test]
fn a_view_that_takes_the_mouse_keeps_it_until_every_button_is_up() {
    let mut scene = Scene::new(Style::default(), Visual::default());
    let root = scene.root();
    let grid = scene.add(root, sized(50.0).listening(Listen::Pointer));
    scene.compute(root, Some((100.0, 100.0)), &mut TextSystem::default());
    let event = |action, at| Some(PointerEvent::Pointer(grid, action, at));

    scene.pointer_moved(root, 10.0, 10.0);
    assert_eq!(
        scene.grab_button(Button::Left),
        event(PointerAction::Pressed(Button::Left), [10.0, 10.0])
    );
    assert_eq!(
        scene.grab_button(Button::Right),
        event(PointerAction::Pressed(Button::Right), [10.0, 10.0])
    );
    scene.release_button(Button::Left);
    let moved = scene.pointer_moved(root, 90.0, 70.0);
    assert!(moved.contains(&event(PointerAction::Moved, [90.0, 70.0]).unwrap()));
    assert_eq!(
        scene.release_button(Button::Right),
        event(PointerAction::Released(Button::Right), [90.0, 70.0])
    );
    assert_eq!(scene.grab_button(Button::Left), None);
}
