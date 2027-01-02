use std::collections::BTreeMap;
use std::path::Path;

use thermal_commands::{TypeModule, TypeNames};

use super::docs::{above, comment};
use super::messages::declare;
use crate::commands::{Describe, Shape};
use crate::{Builder, Error};

const PRELUDE: &str = "// Written by Adler from the app's Rust code.";

/// What a command calls to reach Rust, and the words of TypeScript that Rust lets a parameter have.
#[rustfmt::skip]
const TAKEN: [&str; 29] = [
    "command", "arguments", "case", "catch", "class", "debugger", "default", "delete", "eval",
    "export", "extends", "finally", "function", "implements", "import", "instanceof", "interface",
    "new", "null", "package", "private", "protected", "public", "switch", "throw", "typeof", "var",
    "void", "with",
];

/// Where a type is among the ones the exporter names.
#[derive(Clone, Copy)]
enum Place {
    Accepted(usize),
    Sent(usize),
    Bytes,
}

struct Typed {
    place: Place,
    /// Whether the interface passes a function that hears such values.
    heard: bool,
}

struct Function {
    docs: String,
    name: &'static str,
    arguments: Vec<(&'static str, Typed)>,
    gives: Typed,
}

struct Value {
    docs: String,
    name: &'static str,
    typed: Typed,
    kind: Kind,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Topic,
    TopicFromSetup,
    Event,
}

impl Kind {
    fn function(self) -> &'static str {
        match self {
            Self::Topic => "topic",
            Self::TopicFromSetup => "topicFromSetup",
            Self::Event => "event",
        }
    }

    fn export(self, name: &str) -> String {
        match self {
            Self::Event => camel_case(&format!("on-{name}")),
            _ => camel_case(name),
        }
    }
}

#[derive(Default)]
struct Types {
    module: TypeModule,
    accepted: usize,
    sent: usize,
}

impl Types {
    fn add(&mut self, describe: Describe, sent: bool) -> Option<Typed> {
        let place = match describe.shape {
            Shape::Inside => return None,
            Shape::Bytes => Place::Bytes,
            Shape::Json(definition) if sent || describe.heard => {
                self.module.send(definition);
                self.sent += 1;
                Place::Sent(self.sent - 1)
            }
            Shape::Json(definition) => {
                self.module.accept(definition);
                self.accepted += 1;
                Place::Accepted(self.accepted - 1)
            }
        };
        Some(Typed {
            place,
            heard: describe.heard,
        })
    }

    fn sent(&mut self, describe: Describe) -> Typed {
        self.add(describe, true)
            .expect("what the app sends leaves Rust")
    }
}

pub(super) fn render(app: &Builder) -> Result<String, Error> {
    let mut types = Types::default();
    let near = Path::new(app.manifest.bindings.unwrap_or_default());
    let functions: Vec<_> = app
        .commands
        .iter()
        .map(|command| Function {
            docs: comment(command.docs),
            name: command.name,
            arguments: command
                .arguments
                .iter()
                .filter_map(|&(name, describe)| Some((name, types.add(describe, false)?)))
                .collect(),
            gives: types.sent(command.gives),
        })
        .collect();
    let topics = app.topics.iter().map(|topic| {
        let kind = match topic.from_setup {
            true => Kind::TopicFromSetup,
            false => Kind::Topic,
        };
        (topic.name, topic.place, topic.describe, kind)
    });
    let events = app
        .events
        .iter()
        .map(|event| (event.name, event.place, event.describe, Kind::Event));
    let values: Vec<_> = topics
        .chain(events)
        .map(|(name, place, describe, kind)| Value {
            docs: comment(&above(place, near)),
            name,
            typed: types.sent(describe),
            kind,
        })
        .collect();
    let exports = functions
        .iter()
        .map(|function| (camel_case(function.name), function.name))
        .chain(
            values
                .iter()
                .map(|value| (value.kind.export(value.name), value.name)),
        );
    distinct(exports)?;
    let messages = app
        .manifest
        .languages
        .first()
        .map_or("", |english| english.source);
    let messages = declare(messages);
    let module = types.module.render(PRELUDE, move |names| {
        write(
            &functions,
            &values,
            &names,
            messages.contains("MessageValue"),
        ) + &messages
    })?;
    Ok(tidy(&module))
}

/// Words of TypeScript that are plain names in Rust.
const RESERVED: [&str; 24] = [
    "arguments",
    "case",
    "catch",
    "class",
    "debugger",
    "default",
    "delete",
    "eval",
    "export",
    "extends",
    "finally",
    "function",
    "import",
    "instanceof",
    "interface",
    "new",
    "null",
    "package",
    "private",
    "protected",
    "public",
    "switch",
    "this",
    "void",
];

fn distinct<'a>(exports: impl Iterator<Item = (String, &'a str)>) -> Result<(), Error> {
    let mut known = BTreeMap::new();
    for (export, name) in exports {
        if RESERVED.contains(&export.as_str()) {
            return Err(format!("nothing can be named `{export}` in TypeScript").into());
        }
        if let Some(other) = known.insert(export.clone(), name) {
            return Err(
                format!("`{other}` and `{name}` are both named `{export}` in TypeScript").into(),
            );
        }
    }
    Ok(())
}

fn write(functions: &[Function], values: &[Value], names: &TypeNames, messages: bool) -> String {
    let uses = |kind| values.iter().any(|value| value.kind == kind);
    let imports: Vec<_> = [
        (!functions.is_empty()).then_some("command"),
        uses(Kind::Event).then_some("event"),
        uses(Kind::Topic).then_some("topic"),
        uses(Kind::TopicFromSetup).then_some("topicFromSetup"),
        messages.then_some("type MessageValue"),
    ]
    .into_iter()
    .flatten()
    .collect();
    if imports.is_empty() {
        return String::new();
    }
    let mut module = format!(
        "import {{ {} }} from \"@lantharos/adler\";\n",
        imports.join(", ")
    );
    for function in functions {
        module.push('\n');
        module.push_str(&function.docs);
        module.push_str(&write_function(function, names));
    }
    for value in values {
        module.push('\n');
        module.push_str(&value.docs);
        module.push_str(&format!(
            "export const {} = {}<{}>({:?});\n",
            value.kind.export(value.name),
            value.kind.function(),
            name_of(&value.typed, names),
            value.name,
        ));
    }
    module
}

fn write_function(function: &Function, names: &TypeNames) -> String {
    let mut parameters: Vec<String> = Vec::new();
    let mut can_be_left_out = true;
    for (name, typed) in function.arguments.iter().rev() {
        let name = parameter(name);
        let written = name_of(typed, names);
        can_be_left_out &= written.ends_with(" | null");
        parameters.push(match (typed.heard, can_be_left_out) {
            (true, _) => format!("{name}: (value: {written}) => void"),
            (false, true) => format!("{name}?: {written}"),
            (false, false) => format!("{name}: {written}"),
        });
    }
    parameters.reverse();
    let passed: Vec<String> = function
        .arguments
        .iter()
        .map(|(name, _)| match parameter(name) {
            same if same == *name => same,
            other => format!("{name}: {other}"),
        })
        .collect();
    let values = match passed.is_empty() {
        true => String::new(),
        false => format!(", {{ {} }}", passed.join(", ")),
    };
    let gives = match name_of(&function.gives, names) {
        "null" => "void",
        gives => gives,
    };
    format!(
        "export const {} = ({}) => command<{gives}>({:?}{values});\n",
        camel_case(function.name),
        parameters.join(", "),
        function.name,
    )
}

fn name_of<'a>(typed: &Typed, names: &'a TypeNames) -> &'a str {
    match typed.place {
        Place::Accepted(at) => &names.accepted[at],
        Place::Sent(at) => &names.sent[at],
        Place::Bytes => "Uint8Array",
    }
}

/// What a parameter is called where its own name has a meaning already.
fn parameter(name: &str) -> String {
    let name = camel_case(name);
    match TAKEN.contains(&name.as_str()) {
        true => name + "_",
        false => name,
    }
}

fn camel_case(name: &str) -> String {
    let mut written = String::with_capacity(name.len());
    let words = name
        .split(|letter: char| !letter.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty());
    for word in words {
        if written.is_empty() {
            written.push_str(word);
        } else {
            written.push_str(&word[..1].to_ascii_uppercase());
            written.push_str(&word[1..]);
        }
    }
    written
}

/// Ends the module with one line break, and indents like the rest of an app.
fn tidy(module: &str) -> String {
    let mut tidy: String = module
        .lines()
        .map(|line| {
            let text = line.trim_start_matches('\t');
            let indent = "  ".repeat(line.len() - text.len());
            let text = text.trim_end().replacen("/**  ", "/** ", 1);
            let text = text.replacen(" *  ", " * ", 1);
            format!("{indent}{text}\n")
        })
        .collect();
    while tidy.ends_with("\n\n") {
        tidy.pop();
    }
    tidy
}
