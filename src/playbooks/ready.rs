//! Can playbooks run here? Checked after every unlock, and again while they
//! cannot: installing Ansible turns the section on without a restart.

use crate::{desktop::Session, settings::Settings};
use dioxus::{
    core::{Task, spawn_forever},
    prelude::*,
};
use std::time::Duration;
use vantly_core::ansible::{Readiness, find_ansible, readiness};
use vantly_platform::blocking;

const AGAIN: Duration = Duration::from_secs(5);
/// An Ansible that is there but unfit: checking starts it, so less often.
const AGAIN_SLOW: Duration = Duration::from_secs(30);

/// `None` until the first check is done: nothing is greyed out on a guess.
#[derive(Clone, Copy)]
pub struct AnsibleReady(pub Signal<Option<Readiness>>);

impl AnsibleReady {
    /// Why playbooks cannot run, if they cannot.
    pub fn problem(self) -> Option<Readiness> {
        self.0.read().clone().filter(|state| !state.is_ready())
    }
}

pub fn use_ansible_ready(session: Session, settings: Signal<Settings>) -> AnsibleReady {
    let ready = use_context_provider(|| AnsibleReady(Signal::new_in_scope(None, ScopeId::ROOT)));
    let mut task = use_signal(|| None::<Task>);
    // A memo, so other settings and other effects do not start it over.
    let wanted = use_memo(move || session.read().is_some() && settings.read().playbooks());
    use_effect(move || {
        let wanted = *wanted.read();
        if let Some(old) = task.write().take() {
            old.cancel();
        }
        if wanted {
            task.set(Some(spawn_forever(watch(ready))));
        }
    });
    ready
}

async fn watch(ready: AnsibleReady) {
    let AnsibleReady(mut state) = ready;
    loop {
        let Some(found) = blocking(readiness).await else {
            return;
        };
        let pause = match found {
            Readiness::Ready | Readiness::Missing => AGAIN,
            Readiness::Incomplete | Readiness::Broken(_) => AGAIN_SLOW,
        };
        let done = found.is_ready();
        if state.peek().as_ref() != Some(&found) {
            state.set(Some(found));
        }
        if done {
            return;
        }
        tokio::time::sleep(pause).await;
        // Nothing installed still: only a look at the disk, no state change.
        while state.peek().as_ref() == Some(&Readiness::Missing) && find_ansible().is_none() {
            tokio::time::sleep(AGAIN).await;
        }
    }
}
