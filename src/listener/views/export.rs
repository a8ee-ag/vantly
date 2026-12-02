//! Exports of a tab's conversation, all of it or the marked pieces: a text
//! log, raw bytes of one side, or a capture for Wireshark. Files are written
//! readable by the owner only: a conversation may hold secrets.

use crate::{
    i18n::{Message, Text, use_language},
    listener::{
        Direction, Dropped, Entry,
        manager::{Listeners, Place, Tab},
        to_bin, to_pcap, to_text,
    },
};
use dioxus::prelude::*;
use std::{
    collections::HashSet,
    net::{Ipv4Addr, SocketAddr},
    path::Path,
};
use vantly_platform::blocking;

#[derive(Clone, Copy, PartialEq)]
enum Format {
    Text,
    In,
    Out,
    Pcap,
}

impl Format {
    const ALL: [Format; 4] = [Self::Text, Self::In, Self::Out, Self::Pcap];

    fn label(self) -> &'static str {
        match self {
            Self::Text => ".txt",
            Self::In => ".bin ←",
            Self::Out => ".bin →",
            Self::Pcap => ".pcap",
        }
    }

    fn hint(self) -> Text {
        match self {
            Self::Text => Text::ListenerExportText,
            Self::In => Text::ListenerExportIn,
            Self::Out => Text::ListenerExportOut,
            Self::Pcap => Text::ListenerExportPcap,
        }
    }

    fn suffix(self) -> &'static str {
        match self {
            Self::Text => ".txt",
            Self::In => "-in.bin",
            Self::Out => "-out.bin",
            Self::Pcap => ".pcap",
        }
    }
}

/// `vantly-web-1-8080.pcap`; only safe characters from the server name.
fn file_name(tab: &Tab, format: Format) -> String {
    let place = match &tab.place {
        Place::Mac => "mac".to_owned(),
        Place::Server(server) => server
            .name
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '-'
                }
            })
            .collect(),
    };
    format!("vantly-{place}-{}{}", tab.options.port, format.suffix())
}

fn build(
    tab: &Tab,
    format: Format,
    only: Option<&HashSet<u64>>,
    t: crate::i18n::Language,
) -> Vec<u8> {
    let entries: Vec<&Entry> = tab
        .talk
        .entries()
        .filter(|e| only.is_none_or(|marked| marked.contains(&e.id)))
        .collect();
    // A hand-picked export says nothing about what the memory limit dropped.
    let dropped = if only.is_some() {
        Dropped::default()
    } else {
        tab.talk.dropped()
    };
    match format {
        Format::Text => to_text(entries, dropped, t).into_bytes(),
        Format::In => to_bin(entries, Direction::In),
        Format::Out => to_bin(entries, Direction::Out),
        Format::Pcap => {
            let fallback = SocketAddr::from((Ipv4Addr::LOCALHOST, tab.options.port));
            to_pcap(entries, tab.address.unwrap_or(fallback))
        }
    }
}

fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::{io::Write, os::unix::fs::OpenOptionsExt};
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)?;
    file.write_all(bytes)
}

#[component]
pub(super) fn Export(id: u64, marked: Signal<HashSet<u64>>) -> Element {
    let t = use_language();
    let listeners: Listeners = use_context();
    let mut only_marked = use_signal(|| false);
    let mut outcome = use_signal(|| None::<(bool, Message)>);
    let count = marked.read().len();

    let save = move |format: Format| {
        let picked = marked.peek().clone();
        let only = (*only_marked.peek() && !picked.is_empty()).then_some(&picked);
        let tabs = listeners.tabs.peek();
        let Some(tab) = tabs.iter().find(|tab| tab.id == id) else {
            return;
        };
        let (bytes, name) = (build(tab, format, only, t), file_name(tab, format));
        drop(tabs);
        spawn(async move {
            let dialog = rfd::AsyncFileDialog::new().set_file_name(&name);
            let Some(handle) = dialog.save_file().await else {
                return;
            };
            let path = handle.path().to_path_buf();
            let shown = path.display().to_string();
            let failed =
                |reason: String| Message::from(Text::ListenerExportFailed).with("reason", reason);
            outcome.set(Some(
                match blocking(move || write_private(&path, &bytes)).await {
                    Some(Ok(())) => (
                        true,
                        Message::from(Text::ListenerExported).with("path", shown),
                    ),
                    Some(Err(error)) => (false, failed(error.to_string())),
                    None => (false, failed(t.text(Text::OperationInterrupted).to_owned())),
                },
            ));
        });
    };

    rsx! {
        div { class: "export",
            span { class: "muted small", {t.text(Text::ListenerExport)} }
            for format in Format::ALL {
                button { key: "{format.label()}", title: t.text(format.hint()), onclick: move |_| save(format), "{format.label()}" }
            }
            if count > 0 {
                label { class: "check small",
                    input {
                        r#type: "checkbox",
                        checked: *only_marked.read(),
                        onchange: move |e| only_marked.set(e.checked()),
                    }
                    {t.render(&Message::from(Text::ListenerExportMarked).with("count", count))}
                }
            }
        }
        if let Some((ok, message)) = outcome.read().as_ref() {
            p { class: if *ok { "muted small" } else { "error small" }, {t.render(message)} }
        }
    }
}
