use super::{
    delete::DeleteDialog,
    generate::GenerateDialog,
    import::ImportDialog,
    library::{copy, with_library},
    rename::RenameDialog,
};
use crate::{
    desktop::Session,
    i18n::{Message, Text, use_language},
    keys::{KeyEntry, Origin, library_file},
};
use dioxus::prelude::*;

#[derive(Clone, PartialEq)]
enum Dialog {
    Import,
    Generate,
    Created(KeyEntry),
    Rename(KeyEntry),
    Delete(KeyEntry),
}

#[component]
pub fn KeyList() -> Element {
    let t = use_language();
    let session: Session = use_context();
    let file = use_hook(|| session.peek().as_ref().and_then(library_file));
    let entries = use_signal(Vec::<KeyEntry>::new);
    let error = use_signal(|| None::<Message>);
    let notice = use_signal(|| None::<Message>);
    let mut dialog = use_signal(|| None::<Dialog>);

    let reload = {
        let file = file.clone();
        move || {
            // Signals are Copy; local copies keep this closure `Fn`.
            let (mut entries, mut error) = (entries, error);
            match with_library(&file, |library| library.entries()) {
                Ok(list) => entries.set(list),
                Err(message) => error.set(Some(message)),
            }
        }
    };
    use_hook({
        let reload = reload.clone();
        move || reload()
    });

    rsx! {
        section { class: "servers",
            div { class: "section-head",
                span {}
                div { class: "server-actions",
                    button { onclick: move |_| dialog.set(Some(Dialog::Generate)), {t.text(Text::GenerateKey)} }
                    button { class: "primary", onclick: move |_| dialog.set(Some(Dialog::Import)), {t.text(Text::Import)} }
                }
            }
            if let Some(message) = error.read().as_ref() {
                p { class: "error", role: "alert", {t.render(message)} }
            }
            if let Some(message) = notice.read().as_ref() {
                p { class: "notice", {t.render(message)} }
            }
            if entries.read().is_empty() {
                p { class: "empty", {t.text(Text::KeysEmpty)} }
            }
            ul { class: "server-list",
                for entry in entries.read().iter().cloned() {
                    li { key: "{entry.id}", class: "server",
                        div { class: "server-main",
                            span { class: "server-name", "{entry.name}" }
                            span { class: "badge",
                                if entry.origin == Origin::Generated { {t.text(Text::KeyGenerated)} } else { {t.text(Text::KeyImported)} }
                            }
                            span { class: "server-address", "{entry.algorithm} · {entry.fingerprint}" }
                        }
                        div { class: "server-actions",
                            button {
                                onclick: {
                                    let public = entry.public_openssh.clone();
                                    move |_| copy(&public, notice)
                                },
                                {t.text(Text::CopyPublic)}
                            }
                            button {
                                onclick: {
                                    let entry = entry.clone();
                                    move |_| dialog.set(Some(Dialog::Rename(entry.clone())))
                                },
                                {t.text(Text::Rename)}
                            }
                            button {
                                class: "danger",
                                onclick: {
                                    let entry = entry.clone();
                                    move |_| dialog.set(Some(Dialog::Delete(entry.clone())))
                                },
                                {t.text(Text::Delete)}
                            }
                        }
                    }
                }
            }
        }

        match dialog.read().clone() {
            Some(Dialog::Import) => rsx! {
                ImportDialog {
                    on_done: {
                        let reload = reload.clone();
                        move |entry: KeyEntry| {
                            reload();
                            dialog.set(Some(Dialog::Created(entry)));
                        }
                    },
                    on_cancel: move |_| dialog.set(None),
                    session,
                    file: file.clone(),
                }
            },
            Some(Dialog::Generate) => rsx! {
                GenerateDialog {
                    on_done: {
                        let reload = reload.clone();
                        move |entry: KeyEntry| {
                            reload();
                            dialog.set(Some(Dialog::Created(entry)));
                        }
                    },
                    on_cancel: move |_| dialog.set(None),
                    session,
                    file: file.clone(),
                }
            },
            Some(Dialog::Created(entry)) => rsx! {
                div { class: "overlay",
                    div { class: "dialog",
                        h3 { {t.render(&Message::from(Text::KeySaved).with("name", entry.name.as_str()))} }
                        p { class: "muted", {t.render(&Message::from(Text::Fingerprint).with("fingerprint", entry.fingerprint.as_str()))} }
                        p { {t.text(Text::AddToAuthorizedKeys)} }
                        pre { class: "public-key", "{entry.public_openssh}" }
                        div { class: "dialog-actions",
                            button {
                                onclick: {
                                    let public = entry.public_openssh.clone();
                                    move |_| copy(&public, notice)
                                },
                                {t.text(Text::Copy)}
                            }
                            button { class: "primary", onclick: move |_| dialog.set(None), {t.text(Text::Done)} }
                        }
                    }
                }
            },
            Some(Dialog::Rename(entry)) => rsx! {
                RenameDialog {
                    entry,
                    file: file.clone(),
                    on_done: {
                        let reload = reload.clone();
                        move |_| {
                            reload();
                            dialog.set(None);
                        }
                    },
                    on_cancel: move |_| dialog.set(None),
                }
            },
            Some(Dialog::Delete(entry)) => rsx! {
                DeleteDialog {
                    entry,
                    file: file.clone(),
                    on_done: {
                        let reload = reload.clone();
                        move |_| {
                            reload();
                            dialog.set(None);
                        }
                    },
                    on_cancel: move |_| dialog.set(None),
                }
            },
            None => rsx! {},
        }
    }
}
