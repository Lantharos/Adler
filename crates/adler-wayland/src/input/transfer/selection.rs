use std::sync::Arc;
use wayland_client::protocol::wl_data_source::{self, WlDataSource};
use wayland_client::{Connection, Dispatch, QueueHandle};

use super::drop::Drops;
use crate::state::State;

pub(super) const FILES: &str = "x-special/gnome-copied-files";
pub(super) const URIS: &str = "text/uri-list";
pub(super) const TEXT: &[&str] = &["text/plain;charset=utf-8", "text/plain", "UTF8_STRING"];

/// The best of the kinds of text among what a program offers.
pub(super) fn text_among(mimes: &[String]) -> Option<&'static str> {
    TEXT.iter()
        .copied()
        .find(|text| mimes.iter().any(|mime| mime == text))
}

pub(crate) struct Selection(Vec<(String, Arc<[u8]>)>);

impl Selection {
    pub(crate) fn bytes(mime: &str, data: Vec<u8>) -> Self {
        let data: Arc<[u8]> = data.into();
        if TEXT.contains(&mime) {
            Self(
                TEXT.iter()
                    .map(|key| (key.to_string(), data.clone()))
                    .collect(),
            )
        } else {
            Self(vec![(mime.into(), data)])
        }
    }

    pub(crate) fn files(uris: &[String], cut: bool) -> Self {
        let op = if cut { "cut" } else { "copy" };
        Self(vec![
            (
                FILES.into(),
                format!("{op}\n{}", uris.join("\n")).into_bytes().into(),
            ),
            (
                URIS.into(),
                format!("{}\r\n", uris.join("\r\n")).into_bytes().into(),
            ),
        ])
    }

    pub(crate) fn offer(self, drops: &Drops, serial: u32, qh: &QueueHandle<State>) {
        let types: Vec<_> = self.0.iter().map(|(mime, _)| mime.clone()).collect();
        let source = drops.manager.create_data_source(qh, self);
        for mime in types {
            source.offer(mime);
        }
        drops.device.set_selection(Some(&source), serial);
    }
}

impl Dispatch<WlDataSource, Selection> for State {
    fn event(
        _: &mut Self,
        source: &WlDataSource,
        event: wl_data_source::Event,
        selection: &Selection,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_data_source::Event::Send { mime_type, fd } => {
                let Some((_, bytes)) = selection.0.iter().find(|(key, _)| key == &mime_type) else {
                    return;
                };
                let bytes = bytes.clone();
                super::copy::send(fd, || bytes);
            }
            wl_data_source::Event::Cancelled => source.destroy(),
            _ => {}
        }
    }
}
