//! Installing Vantly's own Ansible, for the whole app: it goes on while the
//! user looks at another section.

use super::ready::AnsibleReady;
use crate::i18n::{Message, Text};
use dioxus::{core::spawn_forever, prelude::*};
use vantly_core::ansible::own::{Install, Installed, OwnAnsible, Progress, Updates};
use vantly_platform::blocking;

#[derive(Clone, Debug, PartialEq)]
pub enum Phase {
    Idle,
    /// `None` until the first report.
    Working(Option<Progress>),
    Done,
    Failed(Message),
}

/// Shared through context; the signals belong to the root scope.
#[derive(Clone, Copy)]
pub struct Installer {
    pub phase: Signal<Phase>,
    /// What is in the copy now.
    pub installed: Signal<Option<Installed>>,
    running: Signal<Option<Install>>,
    ready: AnsibleReady,
}

fn look() -> Option<Installed> {
    OwnAnsible::default_location().and_then(|own| own.installed())
}

pub fn use_installer(ready: AnsibleReady) -> Installer {
    use_context_provider(|| Installer {
        phase: Signal::new_in_scope(Phase::Idle, ScopeId::ROOT),
        installed: Signal::new_in_scope(look(), ScopeId::ROOT),
        running: Signal::new_in_scope(None, ScopeId::ROOT),
        ready,
    })
}

impl Installer {
    pub fn busy(self) -> bool {
        matches!(*self.phase.read(), Phase::Working(_))
    }

    /// Forgets how the last installation ended.
    pub fn reset(mut self) {
        if !matches!(*self.phase.peek(), Phase::Idle | Phase::Working(_)) {
            self.phase.set(Phase::Idle);
        }
    }

    pub fn start(mut self, chosen: Vec<String>) {
        if matches!(*self.phase.peek(), Phase::Working(_)) {
            return;
        }
        let Some(own) = OwnAnsible::default_location() else {
            return self.phase.set(Phase::Failed(Text::NoDataFolder.into()));
        };
        self.phase.set(Phase::Working(None));
        let (install, updates) = Install::start(own, chosen);
        self.running.set(Some(install));
        spawn_forever(follow(self, updates));
    }

    /// The installation reports that it was cancelled.
    pub fn cancel(self) {
        if let Some(install) = self.running.peek().as_ref() {
            install.cancel();
        }
    }

    pub async fn remove(mut self) -> Result<(), Message> {
        if matches!(*self.phase.peek(), Phase::Working(_)) {
            return Err(Text::InstallBusy.into());
        }
        let Some(own) = OwnAnsible::default_location() else {
            return Err(Text::NoDataFolder.into());
        };
        let removed = blocking(move || own.remove()).await;
        self.installed.set(look());
        self.ready.recheck();
        match removed {
            Some(Ok(())) => Ok(()),
            Some(Err(error)) => {
                Err(Message::from(Text::OwnRemoveFailed).with("reason", error.to_string()))
            }
            None => Err(Text::OperationInterrupted.into()),
        }
    }
}

async fn follow(mut installer: Installer, mut updates: Updates) {
    let mut result = Err(Text::OperationInterrupted.into());
    while let Some(mut progress) = updates.recv().await {
        // Only the latest report is shown.
        while let Ok(newer) = updates.try_recv() {
            progress = newer;
        }
        if let Progress::Finished(end) = progress {
            result = end;
            break;
        }
        installer.phase.set(Phase::Working(Some(progress)));
    }
    installer.running.set(None);
    installer.installed.set(look());
    installer.phase.set(match result {
        Ok(()) => Phase::Done,
        Err(message) => Phase::Failed(message),
    });
    installer.ready.recheck();
}
