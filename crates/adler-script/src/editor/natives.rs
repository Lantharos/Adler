use adler_edit::{
    Caret, Command, Document, Edit, Indent, Manners, Modifiers, Press, Pressed, Query, Text,
};
use adler_scene::Fonts;
use serde::{Deserialize, Serialize};

use super::{Documents, Editors};
use crate::desktop::Request;
use crate::natives::request;

pub(crate) fn natives<'s>(
    scope: &mut v8::PinScope<'s, '_>,
) -> impl Iterator<Item = (&'static str, Option<v8::Local<'s, v8::Function>>)> + use<'s> {
    [
        ("editorKey", v8::Function::new(scope, key)),
        ("scrollEditor", v8::Function::new(scope, scroll)),
        ("openDocument", v8::Function::new(scope, open)),
        ("document", v8::Function::new(scope, act)),
    ]
    .into_iter()
}

fn view(
    scope: &mut v8::PinScope,
    id: v8::Local<v8::Value>,
) -> Option<std::rc::Rc<std::cell::RefCell<adler_edit::View>>> {
    let id = id.uint32_value(scope)?;
    let editors = scope.get_slot::<Editors>().expect("set at startup");
    Some(editors.all.get(&id)?.view.clone())
}

/// Does what a key is for in an editor. Says whether that was anything.
fn key(
    scope: &mut v8::PinScope,
    arguments: v8::FunctionCallbackArguments,
    mut result: v8::ReturnValue,
) {
    let Some(view) = view(scope, arguments.get(0)) else {
        return;
    };
    let name = arguments.get(1).to_rust_string_lossy(scope);
    let text = arguments.get(2);
    let text = text.is_string().then(|| text.to_rust_string_lossy(scope));
    let [shift, ctrl, alt] = [3, 4, 5].map(|index| arguments.get(index).is_true());
    let fonts = scope.get_slot::<Fonts>().expect("set at startup").clone();
    let pressed = view.borrow_mut().press(
        &mut fonts.borrow_mut(),
        Press {
            key: &name,
            text: text.as_deref(),
            held: Modifiers { shift, ctrl, alt },
        },
    );
    let taken = match pressed {
        Pressed::Left => false,
        Pressed::Paste => {
            let document = view.borrow().document().map(Document::number);
            if let Some(document) = document {
                request(scope, Request::PasteText(document));
            }
            true
        }
        Pressed::Copy(text) => {
            request(scope, Request::CopyText(text));
            true
        }
        _ => true,
    };
    result.set_bool(taken);
}

/// Scrolls an editor to a distance from the left and from the top, or by it.
fn scroll(scope: &mut v8::PinScope, arguments: v8::FunctionCallbackArguments, _: v8::ReturnValue) {
    let Some(view) = view(scope, arguments.get(0)) else {
        return;
    };
    let [left, top] = [1, 2].map(|index| {
        let value = arguments.get(index);
        value
            .is_number()
            .then(|| value.number_value(scope).unwrap_or_default() as f32)
    });
    let fonts = scope.get_slot::<Fonts>().expect("set at startup").clone();
    let (mut view, system) = (view.borrow_mut(), &mut *fonts.borrow_mut());
    if arguments.get(3).is_true() {
        view.scroll_by(system, [left, top].map(Option::unwrap_or_default));
    } else {
        view.scroll_to(system, left, top);
    }
}

fn open(
    scope: &mut v8::PinScope,
    arguments: v8::FunctionCallbackArguments,
    mut result: v8::ReturnValue,
) {
    let text = arguments.get(0).to_rust_string_lossy(scope);
    let documents = scope.get_slot_mut::<Documents>().expect("set at startup");
    result.set_uint32(documents.open(&text));
}

/// What a script wants done with a document. Places count the units JavaScript counts text in.
#[derive(Deserialize)]
#[serde(tag = "do", rename_all = "camelCase", rename_all_fields = "camelCase")]
enum Act {
    Close,
    Follow,
    Leave,
    Text,
    SelectedText,
    Carets,
    Open {
        text: String,
    },
    SetText {
        text: String,
    },
    Insert {
        text: String,
    },
    Paste,
    Edit {
        edits: Vec<(usize, usize, String)>,
    },
    Select {
        carets: Vec<(usize, usize)>,
    },
    GoTo {
        line: usize,
        column: usize,
    },
    Run {
        command: String,
    },
    Copy,
    Cut,
    Find {
        text: String,
        pattern: bool,
        match_case: bool,
        whole_words: bool,
        here: bool,
    },
    FindNext,
    FindPrevious,
    SelectMatches,
    Replace {
        with: String,
    },
    ReplaceAll {
        with: String,
    },
    Behave(Behaviour),
    Saved,
    CheckSpelling {
        language: Option<String>,
    },
    Misspelled {
        at: Option<usize>,
    },
    Suggest {
        ask: u32,
        word: String,
    },
    Learn {
        word: String,
    },
}

/// What a script changes about how a document behaves. What it leaves out stays.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Behaviour {
    tab_width: Option<u8>,
    indent: Option<Indented>,
    close_brackets: Option<bool>,
    comment: Option<String>,
    read_only: Option<bool>,
}

/// Tabs, a number of spaces, or whether it is tabs at all.
#[derive(Deserialize)]
#[serde(untagged)]
enum Indented {
    Spaces(u8),
    Tabs(Tabs),
    Either(bool),
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Tabs {
    Tabs,
}

impl Behaviour {
    fn change(self, manners: Manners) -> Manners {
        Manners {
            tab_width: self.tab_width.unwrap_or(manners.tab_width),
            indent: match self.indent {
                Some(Indented::Tabs(Tabs::Tabs)) => Some(Indent::Tabs),
                Some(Indented::Spaces(count)) => Some(Indent::Spaces(count)),
                Some(Indented::Either(tabs)) => tabs.then_some(Indent::Tabs),
                None => manners.indent,
            },
            close_brackets: self.close_brackets.unwrap_or(manners.close_brackets),
            comment: match self.comment {
                Some(comment) => Some(comment).filter(|comment| !comment.is_empty()),
                None => manners.comment,
            },
            read_only: self.read_only.unwrap_or(manners.read_only),
        }
    }
}

fn act(
    scope: &mut v8::PinScope,
    arguments: v8::FunctionCallbackArguments,
    mut result: v8::ReturnValue,
) {
    let number = arguments.get(0).uint32_value(scope).unwrap_or_default();
    let written = arguments.get(1).to_rust_string_lossy(scope);
    let act = serde_json::from_str(&written).expect("Adler's own interface wrote it");
    let Some(document) = Document::numbered(number) else {
        return;
    };
    match answer(scope, document, act) {
        Some(Answer::Text(text)) => {
            result.set(v8::String::new(scope, &text).expect("it fits").into());
        }
        Some(Answer::Json(json)) => result.set(crate::runtime::parse_json_or_null(scope, &json)),
        None => {}
    }
}

enum Answer {
    Text(String),
    Json(String),
}

fn json(value: impl Serialize) -> Option<Answer> {
    Some(Answer::Json(
        serde_json::to_string(&value).expect("plain values"),
    ))
}

fn units(text: &Text, range: std::ops::Range<usize>) -> (usize, usize) {
    (text.units(range.start), text.units(range.end))
}

fn documents<'a>(scope: &'a mut v8::PinScope) -> &'a mut Documents {
    scope.get_slot_mut::<Documents>().expect("set at startup")
}

fn copy(scope: &mut v8::PinScope, text: Option<String>) {
    if let Some(text) = text {
        request(scope, Request::CopyText(text));
    }
}

fn answer(scope: &mut v8::PinScope, document: Document, act: Act) -> Option<Answer> {
    let text = document.snapshot();
    match act {
        Act::Close => documents(scope).close(document.number()),
        Act::Follow => documents(scope).follow(document),
        Act::Leave => documents(scope).leave(document.number()),
        Act::Suggest { ask, word } => documents(scope).suggest(document, ask, word),
        Act::Copy => copy(scope, document.copy()),
        Act::Cut => copy(scope, document.cut()),
        Act::Text => return Some(Answer::Text(document.text())),
        Act::SelectedText => return Some(Answer::Text(document.selected_text())),
        Act::Carets => {
            let carets = document.carets().into_iter();
            let places = carets.map(|caret| (text.units(caret.anchor), text.units(caret.head)));
            return json(places.collect::<Vec<_>>());
        }
        Act::Open { text } => document.open(&text),
        Act::SetText { text } => document.set_text(&text),
        Act::Insert { text } => document.insert(&text),
        Act::Paste => request(scope, Request::PasteText(document.number())),
        Act::Edit { edits } => document.edit(edits.into_iter().map(|(start, end, with)| {
            let start = text.at_units(start);
            Edit::new(start..text.at_units(end).max(start), with)
        })),
        Act::Select { carets } => {
            let carets = carets.into_iter();
            document.set_carets(
                carets.map(|(anchor, head)| Caret::new(text.at_units(anchor), text.at_units(head))),
            );
        }
        Act::GoTo { line, column } => document.go_to(line, column),
        Act::Run { command } => match Command::named(&command) {
            Some(command) => document.run(command),
            None => eprintln!("adler: no command for documents is called {command}"),
        },
        Act::Find {
            text,
            pattern,
            match_case,
            whole_words,
            here,
        } => {
            document.find(Query {
                text,
                pattern,
                match_case,
                whole_words,
            });
            if here {
                document.find_here();
            }
        }
        Act::FindNext => document.find_next(),
        Act::FindPrevious => document.find_previous(),
        Act::SelectMatches => document.select_matches(),
        Act::Replace { with } => document.replace(&with),
        Act::ReplaceAll { with } => return json(document.replace_all(&with)),
        Act::Behave(behaviour) => document.set_manners(behaviour.change(document.manners())),
        Act::Saved => document.mark_saved(),
        Act::CheckSpelling { language } => document.check_spelling(language.as_deref()),
        Act::Misspelled { at } => {
            let at = at.map_or(document.main_caret().head, |at| text.at_units(at));
            return json(document.misspelled(at).map(|range| units(&text, range)));
        }
        Act::Learn { word } => document.learn(&word),
    }
    None
}
