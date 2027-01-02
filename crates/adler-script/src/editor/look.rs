use std::collections::HashMap;

use adler_edit::{EditorColors, Look, RunLook};
use adler_scene::Color;
use serde::{Deserialize, Deserializer};

use crate::props::parse_color;

/// What a script says about an editor.
pub(crate) struct EditorProps {
    pub(crate) document: u32,
    pub(crate) look: Look,
    /// Whether it wants to know how far it is scrolled.
    pub(crate) follows: bool,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Written {
    document: u32,
    wrap: bool,
    line_numbers: bool,
    folding: bool,
    current_line: bool,
    marks: bool,
    room_below: f32,
    placeholder: String,
    follows: bool,
    colors: WrittenColors,
    runs: HashMap<String, WrittenRun>,
}

fn color<'de, D: Deserializer<'de>>(from: D) -> Result<Color, D::Error> {
    let hex = String::deserialize(from)?;
    Ok(parse_color(&hex).unwrap_or_default())
}

fn some_color<'de, D: Deserializer<'de>>(from: D) -> Result<Option<Color>, D::Error> {
    Ok(Option::<String>::deserialize(from)?.and_then(|hex| parse_color(&hex)))
}

macro_rules! written_colors {
    ($($name:ident),* $(,)?) => {
        #[derive(Default, Deserialize)]
        #[serde(default, rename_all = "camelCase")]
        struct WrittenColors {
            $(#[serde(deserialize_with = "color")] $name: Color,)*
        }

        impl From<WrittenColors> for EditorColors {
            fn from(written: WrittenColors) -> Self {
                Self { $($name: written.$name,)* }
            }
        }
    };
}

written_colors!(
    caret,
    selection,
    line,
    number,
    current_number,
    bracket,
    wrong,
    found,
    current_found,
    same,
    placeholder,
    fold,
);

#[derive(Default, Deserialize)]
#[serde(default)]
struct WrittenRun {
    #[serde(deserialize_with = "some_color")]
    color: Option<Color>,
    weight: Option<f32>,
    italic: bool,
}

impl EditorProps {
    pub(crate) fn read(json: &str) -> Option<Self> {
        let written: Written = serde_json::from_str(json)
            .inspect_err(|error| eprintln!("adler: an editor's options make no sense: {error}"))
            .ok()?;
        Some(Self {
            document: written.document,
            follows: written.follows,
            look: Look {
                wrap: written.wrap,
                line_numbers: written.line_numbers,
                folding: written.folding,
                current_line: written.current_line,
                marks: written.marks,
                room_below: written.room_below,
                placeholder: written.placeholder,
                colors: written.colors.into(),
                runs: written
                    .runs
                    .into_iter()
                    .map(|(name, run)| {
                        let WrittenRun {
                            color,
                            weight,
                            italic,
                        } = run;
                        (
                            name,
                            RunLook {
                                color,
                                weight,
                                italic,
                            },
                        )
                    })
                    .collect(),
            },
        })
    }
}
