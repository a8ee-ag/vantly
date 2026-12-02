//! The data inspector next to the dump: every reading of the bytes at the
//! cursor, and what the selection is (size, base64, copy).

use crate::{
    i18n::{Message, Text, use_language},
    listener::{Field, base64_decode, read},
};
use dioxus::prelude::*;
use vantly_platform::copy;

/// Decoded base64 shown as text up to this many characters.
const DECODED: usize = 200;

fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<Vec<_>>()
        .join(" ")
}

#[component]
pub(super) fn Inspector(
    cursor: Option<usize>,
    /// From the cursor on: enough for the widest reading.
    at_cursor: Vec<u8>,
    /// The whole selection (capped), empty for a single byte.
    selected: Vec<u8>,
) -> Element {
    let t = use_language();
    let notice = use_signal(|| None::<Message>);
    let Some(cursor) = cursor else {
        return rsx! {
            aside { class: "inspector",
                p { class: "muted small", {t.text(Text::ListenerPickByte)} }
            }
        };
    };
    let decoded = (selected.len() > 1)
        .then(|| base64_decode(&selected))
        .flatten();
    let shown = decoded
        .as_ref()
        .map(|bytes| match std::str::from_utf8(bytes) {
            Ok(text) => text.chars().take(DECODED).collect::<String>(),
            Err(_) => hex(&bytes[..bytes.len().min(DECODED / 3)]),
        });
    let copy_to = move |text: String, mut notice: Signal<Option<Message>>| {
        notice.set(Some(match copy(&text) {
            Ok(()) => Text::ListenerCopied.into(),
            Err(error) => Message::from(Text::CopyFailed).with("reason", error.0),
        }));
    };

    rsx! {
        aside { class: "inspector",
            p { class: "small",
                {t.render(&Message::from(Text::ListenerCursor).with("offset", format!("0x{cursor:x} ({cursor})")))}
            }
            table {
                tbody {
                    for field in Field::ALL {
                        tr { key: "{field.notation()}",
                            th { "{field.notation()}" }
                            td { {read(field, &at_cursor).unwrap_or_else(|| "—".into())} }
                        }
                    }
                }
            }
            if selected.len() > 1 {
                p { class: "small",
                    {t.render(&Message::from(Text::ListenerSelected).with("count", selected.len()))}
                }
                div { class: "server-actions",
                    button {
                        onclick: {
                            let text = hex(&selected);
                            move |_| copy_to(text.clone(), notice)
                        },
                        {t.text(Text::ListenerCopyHex)}
                    }
                    button {
                        onclick: {
                            let text = String::from_utf8_lossy(&selected).into_owned();
                            move |_| copy_to(text.clone(), notice)
                        },
                        {t.text(Text::ListenerCopyText)}
                    }
                }
                if let (Some(bytes), Some(text)) = (decoded.as_ref(), shown) {
                    p { class: "small", {t.render(&Message::from(Text::ListenerBase64).with("bytes", bytes.len()))} }
                    pre { class: "public-key", "{text}" }
                }
            }
            if let Some(message) = notice.read().as_ref() {
                p { class: "muted small", {t.render(message)} }
            }
        }
    }
}
