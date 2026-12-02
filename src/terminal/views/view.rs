use super::{
    page::{dispose, script},
    protocol::{FromPage, IN_FLIGHT, ToPage, batch, failure, link_target, notice},
};
use crate::{
    desktop::Session,
    i18n::{Message, Text, use_language},
    servers::Server,
    terminal::{Event, Input, Shell},
};
use dioxus::prelude::*;

#[component]
pub(super) fn TerminalView(server: Server, active: bool) -> Element {
    let t = use_language();
    let session: Session = use_context();
    let id = server.id.clone();

    // Lives as long as the tab: dropping it drops the shell and its connection.
    use_future({
        let server = server.clone();
        move || {
            let server = server.clone();
            async move {
                let mut page = document::eval(&script(&server.id));
                let (cols, rows) = loop {
                    match page.recv::<FromPage>().await {
                        Ok(FromPage::Size { cols, rows }) => break (cols, rows),
                        Ok(
                            FromPage::Input { .. }
                            | FromPage::Binary { .. }
                            | FromPage::Link { .. }
                            | FromPage::Ack,
                        ) => continue,
                        Err(_) => return,
                    }
                };
                let Some(key) = session.peek().clone() else {
                    return;
                };
                let Some(key_id) = server.key_id.clone() else {
                    let _ = page.send(failure(t.text(Text::SshNoKey)));
                    return;
                };
                let _ = page.send(notice(&t.render(&Message::from(Text::ConnectingTo).with(
                    "target",
                    format!("{}@{}:{}", server.user, server.host, server.port),
                ))));
                let (shell, mut events) = Shell::start(
                    server.clone(),
                    crate::servers::fleet::key_source(key, key_id),
                    cols,
                    rows,
                );
                // Credit for unwritten output in the page; each `Ack` returns one.
                let credit = std::sync::Arc::new(tokio::sync::Semaphore::new(IN_FLIGHT));
                spawn({
                    let credit = credit.clone();
                    async move {
                        let mut held = None;
                        loop {
                            let event = match held.take() {
                                Some(event) => event,
                                None => match events.recv().await {
                                    Some(event) => event,
                                    None => break,
                                },
                            };
                            let message = match event {
                                Event::Connected => continue,
                                Event::Output(data) => {
                                    let (data, next) = batch(data, &mut events);
                                    held = next;
                                    let Ok(slot) = credit.acquire().await else {
                                        break;
                                    };
                                    slot.forget();
                                    ToPage::Out { data }
                                }
                                Event::Clear => ToPage::Clear,
                                Event::Ended(None) => notice(t.text(Text::SessionEnded)),
                                Event::Ended(Some(error)) => failure(&t.render(&error)),
                            };
                            let _ = page.send(message);
                        }
                    }
                });
                while let Ok(message) = page.recv::<FromPage>().await {
                    shell.send(match message {
                        FromPage::Input { data } => Input::Data(data.into_bytes()),
                        FromPage::Binary { data } => Input::Data(data),
                        FromPage::Size { cols, rows } => Input::Resize { cols, rows },
                        FromPage::Link { url } => {
                            if let Some(url) = link_target(&url) {
                                let _ = page.send(ToPage::Open {
                                    url: url.to_owned(),
                                });
                            }
                            continue;
                        }
                        FromPage::Ack => {
                            credit.add_permits(1);
                            continue;
                        }
                    });
                }
            }
        }
    });

    // Closing the tab, locking or any other unmount: the page forgets it too.
    use_drop({
        let id = id.clone();
        move || dispose(&id)
    });

    rsx! {
        div {
            id: "term-{id}",
            class: if active { "terminal-view" } else { "terminal-view hidden" },
        }
    }
}
