//! "Check": sign in, read a couple of facts, and the dialogs that show the
//! result, including confirming a new server's host key.

use crate::{
    desktop::Session,
    i18n::{Message, Text, use_language},
    servers::Server,
    ssh::{self, SshError},
};
use dioxus::prelude::*;
use vantly_platform::{Keychain, blocking};
use vantly_secrets::Keyring;

#[derive(Clone, PartialEq)]
pub(super) enum ProbeState {
    Running(String),
    Done {
        name: String,
        system: String,
        uptime: String,
    },
    Unknown {
        server: Server,
        fingerprint: String,
    },
    Changed {
        name: String,
        expected: String,
        actual: String,
    },
    Failed {
        name: String,
        message: Message,
    },
}

enum ProbeFailure {
    Ssh(SshError),
    Other(Message),
}

/// Connects with the server's library key and runs read-only commands.
pub(super) fn run_probe(session: Session, mut probe: Signal<Option<ProbeState>>, server: Server) {
    let name = server.name.clone();
    let Some(key) = session.peek().clone() else {
        return;
    };
    let Some(key_id) = server.key_id.clone() else {
        probe.set(Some(ProbeState::Failed {
            name,
            message: SshError::NoKey.into(),
        }));
        return;
    };
    probe.set(Some(ProbeState::Running(name.clone())));
    spawn(async move {
        let target = server.clone();
        let result = blocking(move || {
            let signer = Keyring::new(&Keychain)
                .signer(&key, &key_id)
                .map_err(|e| ProbeFailure::Other(e.into()))?;
            ssh::try_block_on(ssh::probe(&target, signer))
                .and_then(|result| result)
                .map_err(ProbeFailure::Ssh)
        })
        .await
        .unwrap_or_else(|| Err(ProbeFailure::Other(Text::CheckInterrupted.into())));
        probe.set(Some(match result {
            Ok(report) => ProbeState::Done {
                name,
                system: report.system,
                uptime: report.uptime,
            },
            Err(ProbeFailure::Ssh(SshError::HostUnknown { fingerprint })) => ProbeState::Unknown {
                server,
                fingerprint,
            },
            Err(ProbeFailure::Ssh(SshError::HostChanged { expected, actual })) => {
                ProbeState::Changed {
                    name,
                    expected,
                    actual,
                }
            }
            Err(ProbeFailure::Ssh(error)) => ProbeState::Failed {
                name,
                message: error.into(),
            },
            Err(ProbeFailure::Other(message)) => ProbeState::Failed { name, message },
        }));
    });
}

/// The check's dialogs; `on_trust` remembers a confirmed host key.
#[component]
pub(super) fn ProbeDialog(
    probe: Signal<Option<ProbeState>>,
    on_trust: EventHandler<(Server, String)>,
) -> Element {
    let t = use_language();
    let mut probe = probe;
    match probe.read().clone() {
        Some(ProbeState::Running(name)) => rsx! {
            div { class: "overlay",
                div { class: "dialog",
                    h3 { {t.render(&Message::from(Text::ProbeConnecting).with("name", name.as_str()))} }
                    p { class: "muted", {t.text(Text::ProbeReadOnly)} }
                }
            }
        },
        Some(ProbeState::Done {
            name,
            system,
            uptime,
        }) => rsx! {
            div { class: "overlay",
                div { class: "dialog",
                    h3 { {t.render(&Message::from(Text::ProbeOnline).with("name", name.as_str()))} }
                    pre { class: "public-key", "{system}\n{uptime}" }
                    div { class: "dialog-actions",
                        button { class: "primary", onclick: move |_| probe.set(None), {t.text(Text::Done)} }
                    }
                }
            }
        },
        Some(ProbeState::Unknown {
            server,
            fingerprint,
        }) => rsx! {
            div { class: "overlay",
                div { class: "dialog",
                    h3 { {t.render(&Message::from(Text::FirstConnection).with("name", server.name.as_str()))} }
                    p { {t.render(&Message::from(Text::ServerPresentedKey).with("target", format!("{}:{}", server.host, server.port)))} }
                    pre { class: "public-key", "{fingerprint}" }
                    p { class: "muted small",
                        {t.text(Text::VerifyFingerprintHint)}
                    }
                    div { class: "dialog-actions",
                        button { onclick: move |_| probe.set(None), {t.text(Text::Cancel)} }
                        button {
                            class: "primary",
                            onclick: {
                                let server = server.clone();
                                let fingerprint = fingerprint.clone();
                                move |_| on_trust.call((server.clone(), fingerprint.clone()))
                            },
                            {t.text(Text::ConfirmAndRemember)}
                        }
                    }
                }
            }
        },
        Some(ProbeState::Changed {
            name,
            expected,
            actual,
        }) => rsx! {
            div { class: "overlay",
                div { class: "dialog alarm",
                    h3 { {t.render(&Message::from(Text::HostKeyChangedTitle).with("name", name.as_str()))} }
                    p { {t.text(Text::HostKeyChangedBody)} }
                    p { class: "muted small", {t.text(Text::Saved)} }
                    pre { class: "public-key", "{expected}" }
                    p { class: "muted small", {t.text(Text::ServerSent)} }
                    pre { class: "public-key", "{actual}" }
                    p { class: "muted small", {t.text(Text::HostKeyChangedHint)} }
                    div { class: "dialog-actions",
                        button { class: "primary", onclick: move |_| probe.set(None), {t.text(Text::Understood)} }
                    }
                }
            }
        },
        Some(ProbeState::Failed { name, message }) => rsx! {
            div { class: "overlay",
                div { class: "dialog",
                    h3 { {t.render(&Message::from(Text::ConnectFailed).with("name", name.as_str()))} }
                    p { class: "error", {t.render(&message)} }
                    div { class: "dialog-actions",
                        button { class: "primary", onclick: move |_| probe.set(None), {t.text(Text::Close)} }
                    }
                }
            }
        },
        None => rsx! {},
    }
}
