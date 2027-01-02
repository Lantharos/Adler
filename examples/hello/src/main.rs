use adler_shell::taffy::prelude::*;
use adler_shell::{
    App, AppOptions, Border, Color, Element, Event, PointerEvent, Role, Scene, TextStyle, Variants,
    Visual, syms,
};

fn main() -> Result<(), adler_shell::Error> {
    let surface = Color::hex(0x18181c);
    let raised = Color::hex(0x26262c);
    let raised_hover = Color::hex(0x2e2e35);
    let outline = Border {
        width: 1.0,
        color: Color::hex(0x3a3a42),
    };
    let ink = Color::hex(0xf2f2f5);
    let quiet = Color::hex(0x9a9aa3);
    let accent = Color::hex(0x5b8cff);

    let idle = Visual {
        background: raised,
        border: outline,
        radius: 12.0,
        ..Default::default()
    };
    let hovered = Visual {
        background: raised_hover,
        ..idle
    };
    let pressed = Visual {
        background: Color::hex(0x34343c),
        ..idle
    };
    let selected = Visual {
        background: accent,
        border: Border::default(),
        radius: 12.0,
        ..Default::default()
    };
    let selected_hover = Visual {
        background: Color::hex(0x6b97ff),
        ..selected
    };
    let selected_pressed = Visual {
        background: Color::hex(0x4f7fef),
        ..selected
    };

    let mut scene = Scene::new(
        Style {
            size: Size {
                width: percent(1.0),
                height: percent(1.0),
            },
            flex_direction: FlexDirection::Column,
            padding: length(24.0),
            gap: length(16.0),
            ..Default::default()
        },
        Visual {
            background: surface,
            ..Default::default()
        },
    );
    let root = scene.root();

    scene.add(
        root,
        Element::new(Style::default()).text(
            "Adler",
            TextStyle {
                size: 28.0,
                weight: 600.0,
                ..Default::default()
            },
            ink,
        ),
    );

    let row = scene.add(
        root,
        Element::new(Style {
            gap: length(12.0),
            ..Default::default()
        }),
    );
    let buttons: Vec<_> = ["Files", "Terminal", "Settings"]
        .into_iter()
        .map(|label| {
            scene.add(
                row,
                Element::new(Style {
                    padding: Rect {
                        left: length(18.0),
                        right: length(18.0),
                        top: length(10.0),
                        bottom: length(10.0),
                    },
                    ..Default::default()
                })
                .visual(idle)
                .hover(hovered)
                .pressed(pressed)
                .text(
                    label,
                    TextStyle {
                        size: 15.0,
                        weight: 500.0,
                        ..Default::default()
                    },
                    ink,
                ),
            )
        })
        .collect();
    scene.set_visual(buttons[0], selected);
    scene.set_states(
        buttons[0],
        Variants {
            hover: Some(selected_hover),
            pressed: Some(selected_pressed),
            ..Default::default()
        },
    );

    let mut typed = String::from("Type here");
    let card = scene.add(
        root,
        Element::new(Style {
            padding: length(16.0),
            max_size: Size {
                width: length(420.0),
                height: auto(),
            },
            ..Default::default()
        })
        .visual(Visual {
            background: raised,
            radius: 18.0,
            ..Default::default()
        })
        .text(
            typed.clone(),
            TextStyle {
                size: 14.0,
                weight: 400.0,
                ..Default::default()
            },
            quiet,
        ),
    );

    App::new(
        AppOptions {
            role: Role::Toplevel {
                tag: None,
                title: "Adler".into(),
                app_id: "com.lantharos.AdlerHello".into(),
                min_size: (0, 0),
            },
            width: 560,
            height: 300,
            list_toplevels: false,
            reopen_lost: false,
        },
        scene,
    )?
    .run(move |scene, _, event| match event {
        Event::Pointer(PointerEvent::Click(clicked)) => {
            for &button in &buttons {
                if button == clicked {
                    scene.set_visual(button, selected);
                    scene.set_states(
                        button,
                        Variants {
                            hover: Some(selected_hover),
                            pressed: Some(selected_pressed),
                            ..Default::default()
                        },
                    );
                } else {
                    scene.set_visual(button, idle);
                    scene.set_states(
                        button,
                        Variants {
                            hover: Some(hovered),
                            pressed: Some(pressed),
                            ..Default::default()
                        },
                    );
                }
            }
        }
        Event::Key(key) => {
            if key.keysym == syms::BackSpace {
                typed.pop();
            } else if let Some(text) = key.text.filter(|text| !text.contains(char::is_control)) {
                typed.push_str(&text);
            }
            scene.set_text(card, &typed);
        }
        Event::PortalParent
        | Event::Toplevels
        | Event::Screen
        | Event::Outputs
        | Event::Dismissed(_)
        | Event::ParentPress(..)
        | Event::SheetColor(..)
        | Event::Blur(_)
        | Event::Pointer(_)
        | Event::Inked(..)
        | Event::Files(..)
        | Event::FileSelection(_)
        | Event::Pasted(..)
        | Event::Composed(..)
        | Event::KeyReleased(_)
        | Event::Scroll(_)
        | Event::Ready(_)
        | Event::Due
        | Event::Shortcut(_)
        | Event::LockKeys(_)
        | Event::Idle(..)
        | Event::Overlap(..)
        | Event::InputSources
        | Event::InputMode
        | Event::Displays(_)
        | Event::WindowFocus(_)
        | Event::WindowShown(_)
        | Event::Modifiers(_)
        | Event::Workspaces(..)
        | Event::Motion(_)
        | Event::Swipe(_)
        | Event::BoardNote(..)
        | Event::Focus(_)
        | Event::TextDropped(..)
        | Event::SelectText(..)
        | Event::ReplaceText(..)
        | Event::WorkspacePointed(..) => {}
    })
}
