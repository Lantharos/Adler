//! What the program behind an interface sends it, and the commands that come back.

use smallvec::smallvec;

use crate::Error;
use crate::runtime::{Script, parse_json_or_null};

/// Something a program hands to its interface.
#[derive(Debug, PartialEq)]
pub enum Payload {
    Json(String),
    Bytes(Vec<u8>),
}

#[derive(Debug, PartialEq)]
pub enum Delivery {
    /// The value a topic has now.
    Topic(&'static str, String),
    /// Something that happened.
    Event(&'static str, Payload),
    /// Something for a channel the interface opened with a command.
    Message(u32, Payload),
    /// Nothing more comes through a channel.
    Closed(u32),
    /// What a command gave.
    Answer(u32, Payload),
    /// Why a command failed.
    Refusal(u32, String),
}

/// A command the interface calls.
#[derive(Clone, Debug, PartialEq)]
pub struct Call {
    /// What its answer goes by.
    pub id: u32,
    pub name: String,
    /// A JSON object with the command's arguments.
    pub values: String,
    /// The arguments that are bytes, by name.
    pub bytes: Vec<(String, Vec<u8>)>,
}

impl Script {
    /// Hands everything over in one go, so the interface changes once.
    pub fn deliver(&mut self, deliveries: Vec<Delivery>) -> Result<(), Error> {
        if deliveries.is_empty() {
            return Ok(());
        }
        self.call("deliver", |scope| {
            let mut items = Vec::with_capacity(deliveries.len() * 3);
            for delivery in deliveries {
                items.extend(item(scope, delivery));
            }
            smallvec![v8::Array::new_with_elements(scope, &items).into()]
        })
    }
}

fn item<'s>(scope: &mut v8::PinScope<'s, '_>, delivery: Delivery) -> [v8::Local<'s, v8::Value>; 3] {
    let (kind, key, value) = match delivery {
        Delivery::Topic(name, json) => (0, text(scope, name), parse_json_or_null(scope, &json)),
        Delivery::Event(name, payload) => (1, text(scope, name), value(scope, payload)),
        Delivery::Message(channel, payload) => (2, number(scope, channel), value(scope, payload)),
        Delivery::Closed(channel) => (3, number(scope, channel), v8::undefined(scope).into()),
        Delivery::Answer(call, payload) => (4, number(scope, call), value(scope, payload)),
        Delivery::Refusal(call, reason) => (5, number(scope, call), text(scope, &reason)),
    };
    [number(scope, kind), key, value]
}

fn number<'s>(scope: &mut v8::PinScope<'s, '_>, number: u32) -> v8::Local<'s, v8::Value> {
    v8::Integer::new_from_unsigned(scope, number).into()
}

fn text<'s>(scope: &mut v8::PinScope<'s, '_>, text: &str) -> v8::Local<'s, v8::Value> {
    v8::String::new(scope, text)
        .unwrap_or_else(|| v8::String::empty(scope))
        .into()
}

fn value<'s>(scope: &mut v8::PinScope<'s, '_>, payload: Payload) -> v8::Local<'s, v8::Value> {
    match payload {
        Payload::Json(json) => parse_json_or_null(scope, &json),
        Payload::Bytes(bytes) => {
            let length = bytes.len();
            let store = v8::ArrayBuffer::new_backing_store_from_vec(bytes).make_shared();
            let buffer = v8::ArrayBuffer::with_backing_store(scope, &store);
            v8::Uint8Array::new(scope, buffer, 0, length)
                .expect("a view of the whole buffer")
                .into()
        }
    }
}
