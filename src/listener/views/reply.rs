//! The reply line: text with a chosen line ending, or bytes in hex.

use crate::{
    i18n::{Message, Text, use_language},
    listener::{Command, manager::Listeners, parse_hex},
};
use dioxus::prelude::*;

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Text,
    Hex,
}

#[derive(Clone, Copy, PartialEq)]
enum Ending {
    Lf,
    CrLf,
    Nothing,
}

impl Ending {
    const ALL: [Ending; 3] = [Self::Lf, Self::CrLf, Self::Nothing];

    fn bytes(self) -> &'static [u8] {
        match self {
            Self::Lf => b"\n",
            Self::CrLf => b"\r\n",
            Self::Nothing => b"",
        }
    }

    fn code(self) -> &'static str {
        match self {
            Self::Lf => "lf",
            Self::CrLf => "crlf",
            Self::Nothing => "none",
        }
    }
}

#[component]
pub(super) fn Reply(id: u64, connected: bool) -> Element {
    let t = use_language();
    let listeners: Listeners = use_context();
    let mut text = use_signal(String::new);
    let mut mode = use_signal(|| Mode::Text);
    let mut ending = use_signal(|| Ending::Lf);
    let mut error = use_signal(|| None::<Message>);

    let send = move |event: FormEvent| {
        event.prevent_default();
        let typed = text.peek().clone();
        let bytes = match *mode.peek() {
            Mode::Text => [typed.as_bytes(), ending.peek().bytes()].concat(),
            Mode::Hex => match parse_hex(&typed) {
                Ok(bytes) => bytes,
                Err(problem) => {
                    error.set(Some(problem.into()));
                    return;
                }
            },
        };
        if bytes.is_empty() {
            return;
        }
        listeners.send(id, Command::Send(bytes));
        text.set(String::new());
        error.set(None);
    };
    let placeholder = match (connected, *mode.read()) {
        (false, _) => t.text(Text::ListenerNoClient),
        (true, Mode::Text) => t.text(Text::ListenerReplyPlaceholder),
        (true, Mode::Hex) => t.text(Text::ListenerHexPlaceholder),
    };

    rsx! {
        form { class: "listener-reply", onsubmit: send,
            select {
                title: t.text(Text::ListenerReplyMode),
                onchange: move |e| {
                    mode.set(if e.value() == "hex" { Mode::Hex } else { Mode::Text });
                    error.set(None);
                },
                option { value: "text", selected: *mode.read() == Mode::Text, {t.text(Text::ListenerModeText)} }
                option { value: "hex", selected: *mode.read() == Mode::Hex, "Hex" }
            }
            input {
                class: if *mode.read() == Mode::Hex { "mono" } else { "" },
                value: "{text}",
                disabled: !connected,
                spellcheck: false,
                placeholder,
                oninput: move |e| {
                    text.set(e.value());
                    error.set(None);
                },
            }
            if *mode.read() == Mode::Text {
                select {
                    title: t.text(Text::ListenerEnding),
                    onchange: move |e| {
                        if let Some(chosen) = Ending::ALL.into_iter().find(|c| c.code() == e.value()) {
                            ending.set(chosen);
                        }
                    },
                    option { value: "lf", selected: *ending.read() == Ending::Lf, "\\n" }
                    option { value: "crlf", selected: *ending.read() == Ending::CrLf, "\\r\\n" }
                    option { value: "none", selected: *ending.read() == Ending::Nothing, {t.text(Text::ListenerEndingNone)} }
                }
            }
            button { class: "primary", r#type: "submit", disabled: !connected, {t.text(Text::ListenerSend)} }
        }
        if let Some(message) = error.read().as_ref() {
            p { class: "error small", role: "alert", {t.render(message)} }
        }
    }
}
