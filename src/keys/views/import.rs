use super::library::with_library_off_thread;
use crate::{
    desktop::Session,
    i18n::{Message, Text, use_language},
    keys::KeyEntry,
    storage::JsonFile,
};
use dioxus::prelude::*;
use vantly_secrets::{KeyError, check_key_limits};
use zeroize::Zeroizing;

/// Key files are a few kilobytes; anything larger is not a key.
const MAX_KEY_FILE: u64 = 64 * 1024;

/// A chosen key file stays in Rust memory, never in the page's input fields.
#[derive(Clone)]
struct ChosenFile {
    name: String,
    text: std::rc::Rc<Zeroizing<String>>,
}

#[component]
pub(super) fn ImportDialog(
    session: Session,
    file: Option<JsonFile>,
    on_done: EventHandler<KeyEntry>,
    on_cancel: EventHandler<()>,
) -> Element {
    let t = use_language();
    let mut name = use_signal(String::new);
    // Secrets typed or pasted: wiped when replaced, cleared or dropped with
    // the dialog. The fields are not bound back (`value:`), so a render never
    // writes the secret into the page again.
    let mut pasted = use_signal(Zeroizing::<String>::default);
    let mut passphrase = use_signal(Zeroizing::<String>::default);
    let mut chosen = use_signal(|| None::<ChosenFile>);
    let mut needs_passphrase = use_signal(|| false);
    let mut error = use_signal(|| None::<Message>);
    let mut busy = use_signal(|| false);

    let pick = move |_| {
        spawn(async move {
            let start = dirs::home_dir().map(|home| home.join(".ssh"));
            let mut dialog = rfd::AsyncFileDialog::new().set_title(t.text(Text::ChoosePrivateKey));
            if let Some(dir) = start {
                dialog = dialog.set_directory(dir);
            }
            let Some(handle) = dialog.pick_file().await else {
                return;
            };
            let path = handle.path().to_path_buf();
            let too_big = std::fs::metadata(&path)
                .map(|m| m.len() > MAX_KEY_FILE)
                .unwrap_or(true);
            if too_big {
                error.set(Some(Text::KeyFileTooBig.into()));
                return;
            }
            match std::fs::read_to_string(&path) {
                Ok(text) => {
                    let file_name = path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    if name.peek().trim().is_empty() {
                        name.set(file_name.clone());
                    }
                    chosen.set(Some(ChosenFile {
                        name: file_name,
                        text: std::rc::Rc::new(Zeroizing::new(text)),
                    }));
                    pasted.set(Zeroizing::default());
                    error.set(None);
                }
                Err(e) => error.set(Some(
                    Message::from(Text::FileReadFailed).with("reason", e.to_string()),
                )),
            }
        });
    };

    let submit = move |event: FormEvent| {
        event.prevent_default();
        if *busy.peek() {
            return;
        }
        let Some(key) = session.peek().clone() else {
            return;
        };
        let text: Zeroizing<String> = match chosen.peek().as_ref() {
            Some(file) => Zeroizing::new(file.text.as_str().to_owned()),
            None => pasted.peek().clone(),
        };
        if text.trim().is_empty() {
            error.set(Some(Text::KeyFileOrText.into()));
            return;
        }
        // Size and KDF cost are checked cheaply before anything is decrypted:
        // a planted key can't hang the UI.
        if let Err(limit) = check_key_limits(text.trim()) {
            error.set(Some(KeyError::from(limit).into()));
            return;
        }
        let pass = passphrase.peek().clone();
        let key_name = name.peek().clone();
        let file = file.clone();
        busy.set(true);
        error.set(None);
        spawn(async move {
            let result = with_library_off_thread(file, move |library| {
                library.import(&key, &key_name, &text, Some(pass.as_str()))
            })
            .await;
            busy.set(false);
            match result {
                Ok(entry) => {
                    passphrase.set(Zeroizing::default());
                    pasted.set(Zeroizing::default());
                    on_done.call(entry);
                }
                Err(message) => {
                    if message == Message::from(KeyError::NeedsPassphrase) {
                        needs_passphrase.set(true);
                    }
                    error.set(Some(message));
                }
            }
        });
    };

    rsx! {
        div { class: "overlay",
            form { class: "dialog wide", onsubmit: submit,
                h3 { {t.text(Text::ImportKey)} }
                label { {t.text(Text::Name)}
                    input { value: "{name}", placeholder: t.text(Text::KeyNamePlaceholder), oninput: move |e| name.set(e.value()) }
                }
                div { class: "row",
                    button { r#type: "button", onclick: pick, {t.text(Text::ChooseFile)} }
                    if let Some(file) = chosen.read().as_ref() {
                        span { class: "muted", {t.render(&Message::from(Text::FileName).with("name", file.name.as_str()))} }
                        button { r#type: "button", onclick: move |_| chosen.set(None), {t.text(Text::Remove)} }
                    }
                }
                if chosen.read().is_none() {
                    label { {t.text(Text::OrPasteKey)}
                        textarea {
                            class: "key-text",
                            spellcheck: false,
                            autocomplete: "off",
                            placeholder: "-----BEGIN OPENSSH PRIVATE KEY-----",
                            // The event's string moves into `Zeroizing`: no unwiped copy.
                            oninput: move |e| pasted.set(Zeroizing::new(e.value())),
                        }
                    }
                }
                if *needs_passphrase.read() || !passphrase.read().is_empty() {
                    label { {t.text(Text::KeyPassphraseLabel)}
                        input {
                            r#type: "password",
                            autocomplete: "off",
                            oninput: move |e| passphrase.set(Zeroizing::new(e.value())),
                        }
                    }
                } else {
                    button { r#type: "button", class: "link", onclick: move |_| needs_passphrase.set(true), {t.text(Text::KeyHasPassphrase)} }
                }
                if let Some(message) = error.read().as_ref() {
                    p { class: "error", role: "alert", {t.render(message)} }
                }
                div { class: "dialog-actions",
                    button { r#type: "button", disabled: *busy.read(), onclick: move |_| on_cancel.call(()), {t.text(Text::Cancel)} }
                    button { class: "primary", r#type: "submit", disabled: *busy.read(), {t.text(Text::Import)} }
                }
            }
        }
    }
}
