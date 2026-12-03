use super::{blocked::Blocked, editor::Editor, launch::Launch, list::PlaybookList, run::RunScreen};
use crate::{
    desktop::Session,
    i18n::{Message, Text},
    playbooks::{Playbook, PlaybookStore, ready::AnsibleReady},
};
use dioxus::prelude::*;

/// The section's shared state: the list as loaded, why it did not load,
/// and the module list for hints once `ansible-doc` gave it.
#[derive(Clone, Copy)]
pub(super) struct Shelf {
    pub list: Signal<Vec<Playbook>>,
    /// Set when `playbooks.json` could not be read: saving stays off.
    pub load_error: Signal<Option<Message>>,
    pub modules: Signal<Option<Vec<(String, String)>>>,
    session: Session,
}

impl Shelf {
    /// Saves `next` and shows it; on failure nothing changes.
    pub fn save(mut self, next: Vec<Playbook>) -> Result<(), Message> {
        if self.load_error.peek().is_some() {
            return Err(Text::PlaybooksReadOnly.into());
        }
        let key = self
            .session
            .peek()
            .clone()
            .ok_or(Message::from(Text::AppLocked))?;
        let store =
            PlaybookStore::default_location(&key).ok_or(Message::from(Text::NoDataFolder))?;
        store.save(&next).map_err(Message::from)?;
        self.list.set(next);
        Ok(())
    }
}

/// What the section shows.
#[derive(Clone, PartialEq)]
pub(super) enum View {
    List,
    /// `None`: a new playbook.
    Edit(Option<String>),
    /// The list with the launch dialog over it.
    Launch(String),
    Run(u64),
}

#[component]
pub fn PlaybooksPage(on_hide: EventHandler<()>) -> Element {
    let session: Session = use_context();
    let shelf = use_context_provider(|| {
        let loaded = match session
            .peek()
            .as_ref()
            .and_then(PlaybookStore::default_location)
        {
            Some(store) => store.load().map_err(Message::from),
            None => Err(Text::NoDataFolder.into()),
        };
        let (list, error) = match loaded {
            Ok(list) => (list, None),
            Err(message) => (Vec::new(), Some(message)),
        };
        Shelf {
            list: Signal::new(list),
            load_error: Signal::new(error),
            modules: Signal::new(None),
            session,
        }
    });
    let mut view = use_signal(|| View::List);
    let _ = shelf;
    let ready: AnsibleReady = use_context();
    let problem = ready.problem();

    rsx! {
        match view.read().clone() {
            View::Edit(id) => rsx! {
                Editor { key: "{id:?}", id, on_close: move |_| view.set(View::List) }
            },
            View::Run(id) => rsx! {
                RunScreen { key: "{id}", id, on_back: move |_| view.set(View::List) }
            },
            // Only the list is greyed out: an open editor or run stays usable.
            View::List if problem.is_some() => rsx! {
                div { class: "blocked",
                    div { class: "blocked-under", inert: true, aria_hidden: "true",
                        PlaybookList { on_open: |_| {}, on_launch: |_| {}, on_run: |_| {} }
                    }
                    if let Some(problem) = problem {
                        Blocked { problem, on_hide }
                    }
                }
            },
            View::List => rsx! {
                PlaybookList { on_open: move |id| view.set(View::Edit(id)), on_launch: move |id| view.set(View::Launch(id)), on_run: move |id| view.set(View::Run(id)) }
            },
            View::Launch(id) => rsx! {
                PlaybookList { on_open: move |id| view.set(View::Edit(id)), on_launch: move |id| view.set(View::Launch(id)), on_run: move |id| view.set(View::Run(id)) }
                Launch { id, on_cancel: move |_| view.set(View::List), on_started: move |run| view.set(View::Run(run)) }
            },
        }
    }
}
