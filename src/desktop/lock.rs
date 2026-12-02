//! The lock screen: Touch ID unlock, sealing old files, and forgetting keys
//! whose session key is lost.

use super::{Session, banners::SealedNotice};
use crate::{
    i18n::{Message, Text, use_language},
    keys::{LibraryError, forget_lost, has_saved_keys},
    settings::Settings,
    storage,
};
use dioxus::prelude::*;
use vantly_platform::{Enclave, Keychain, blocking, confirm_user};
use vantly_secrets::{SecretError, UnlockError};

#[component]
pub(super) fn LockScreen(on_unlock: EventHandler<()>) -> Element {
    let t = use_language();
    let preferences: Signal<Settings> = use_context();
    // The rain starts once the backdrop is on the page and stops by itself
    // when the lock screen goes away.
    use_effect(move || {
        let lock = preferences.read().lock;
        if lock.rain {
            document::eval(&super::rain::lock(lock));
        } else {
            document::eval(super::rain::STOP);
        }
    });
    let mut session: Session = use_context();
    let SealedNotice(mut notice) = use_context();
    let mut busy = use_signal(|| false);
    let mut error = use_signal(|| None::<Message>);
    // The session key is gone: offer to forget the keys it sealed.
    let mut lost = use_signal(|| false);
    let mut confirm_reset = use_signal(|| false);

    let unlock = move |_| {
        if *busy.peek() {
            return;
        }
        busy.set(true);
        error.set(None);
        spawn(async move {
            let reason = t.text(Text::UnlockReason);
            let result = blocking(move || {
                // An unreadable list counts as "keys were added": it must
                // never lead to a new session key. If that answer matters
                // (no session key in the keychain), its read error is shown.
                let saved = has_saved_keys();
                let key = vantly_secrets::unlock(
                    &Enclave,
                    &Keychain,
                    *saved.as_ref().unwrap_or(&true),
                    reason,
                )
                .map_err(|failure| match (&failure, &saved) {
                    (UnlockError::Lost, Err(unreadable)) => (false, Message::from(unreadable)),
                    _ => (failure == UnlockError::Lost, Message::from(&failure)),
                })?;
                // Before anything reads them: files from before encryption get sealed.
                let sealed_now = match storage::data_dir() {
                    Some(dir) => storage::migrate(&dir, &key, &Keychain)
                        .map_err(|failure| (false, Message::from(&failure)))?,
                    None => Vec::new(),
                };
                Ok::<_, (bool, Message)>((key, !sealed_now.is_empty()))
            })
            .await;
            busy.set(false);
            match result {
                Some(Ok((key, sealed_now))) => {
                    if sealed_now {
                        notice.set(true);
                    }
                    on_unlock.call(());
                    session.set(Some(key));
                }
                Some(Err((is_lost, message))) => {
                    lost.set(is_lost);
                    error.set(Some(message));
                }
                None => error.set(Some(Text::UnlockInterrupted.into())),
            }
        });
    };

    // Off the UI thread: Touch ID, then keychain calls. `found`: the session
    // key turned out to be there after all, so nothing is lost.
    let reset = move |_| {
        confirm_reset.set(false);
        if *busy.peek() {
            return;
        }
        busy.set(true);
        error.set(None);
        spawn(async move {
            let reason = t.text(Text::DeleteSavedReason);
            let outcome = blocking(move || {
                // Deleting is final: the same proof of the user as unlocking.
                confirm_user(reason).map_err(|failure| (false, Message::from(&failure)))?;
                let forget = || {
                    let accounts = Keychain
                        .accounts("")
                        .map_err(|failure| SecretError::Keychain(failure.0))?;
                    forget_lost(&Keychain, &accounts)
                };
                forget().map_err(|failure: LibraryError| {
                    (
                        matches!(failure, LibraryError::SessionKeyFound),
                        Message::from(&failure),
                    )
                })
            })
            .await;
            busy.set(false);
            match outcome {
                Some(Ok(())) => lost.set(false),
                Some(Err((found, message))) => {
                    if found {
                        lost.set(false);
                    }
                    error.set(Some(message));
                }
                None => error.set(Some(Text::UnlockInterrupted.into())),
            }
        });
    };

    rsx! {
        div { id: "lock-rain", class: "lock-rain" }
        section { class: "lock-screen",
            h2 { {t.text(Text::LockedTitle)} }
            p { class: "muted", {t.text(Text::LockedHint)} }
            button { class: "primary", disabled: *busy.read(), onclick: unlock,
                if *busy.read() { {t.text(Text::WaitingConfirmation)} } else { {t.text(Text::Unlock)} }
            }
            if let Some(failure) = error.read().as_ref() {
                p { class: "error", role: "alert", {t.render(failure)} }
            }
            if lost() {
                button { class: "danger", disabled: *busy.read(), onclick: move |_| confirm_reset.set(true), {t.text(Text::DeleteSavedKeys)} }
            }
        }
        if *confirm_reset.read() {
            div { class: "overlay",
                div { class: "dialog",
                    h3 { {t.text(Text::DeleteSavedKeysTitle)} }
                    p { {t.text(Text::DeleteSavedKeysBody)} }
                    div { class: "dialog-actions",
                        button { onclick: move |_| confirm_reset.set(false), {t.text(Text::Cancel)} }
                        button { class: "danger", onclick: reset, {t.text(Text::Delete)} }
                    }
                }
            }
        }
    }
}
