use crate::{
    i18n::Message,
    settings::{Settings, save},
};
use dioxus::prelude::*;

/// Saves a changed copy, then shows it; on failure nothing changes and the
/// caller shows the error (and puts its controls back, see `SettingsPage`).
pub fn change(
    mut settings: Signal<Settings>,
    update: impl FnOnce(&mut Settings),
) -> Result<(), Message> {
    let mut next = settings.peek().clone();
    update(&mut next);
    save(&next)?;
    settings.set(next);
    Ok(())
}

/// How the page's controls save: a failed save shows its error, and a new
/// `revision` rebuilds the controls from the settings actually in effect.
pub(super) fn saver(
    settings: Signal<Settings>,
    mut error: Signal<Option<Message>>,
    mut revision: Signal<u32>,
) -> impl FnMut(&dyn Fn(&mut Settings)) + Copy {
    move |update: &dyn Fn(&mut Settings)| {
        let outcome = change(settings, |next| update(next));
        if outcome.is_err() {
            revision += 1;
        }
        error.set(outcome.err());
    }
}
