use adler::taffy::prelude::*;
use adler::{App, AppOptions, Border, Color, Element, Scene, TextStyle, Visual};

fn main() -> Result<(), adler::Error> {
    let surface = Color::hex(0x18181c);
    let raised = Color::hex(0x26262c);
    let ink = Color::hex(0xf2f2f5);
    let quiet = Color::hex(0x9a9aa3);
    let accent = Color::hex(0x5b8cff);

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
    for (label, filled) in [("Files", true), ("Terminal", false), ("Settings", false)] {
        let visual = if filled {
            Visual {
                background: accent,
                radius: 12.0,
                ..Default::default()
            }
        } else {
            Visual {
                background: raised,
                border: Border {
                    width: 1.0,
                    color: Color::hex(0x3a3a42),
                },
                radius: 12.0,
            }
        };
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
            .visual(visual)
            .text(
                label,
                TextStyle {
                    size: 15.0,
                    weight: 500.0,
                },
                ink,
            ),
        );
    }

    scene.add(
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
            "Vulkan squircles and text, laid out with Taffy and shaped with Parley.",
            TextStyle {
                size: 14.0,
                weight: 400.0,
            },
            quiet,
        ),
    );

    App::new(
        AppOptions {
            title: "Adler".into(),
            app_id: "com.lantharos.AdlerHello".into(),
            width: 560,
            height: 300,
        },
        scene,
    )?
    .run()
}
