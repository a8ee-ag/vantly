//! Locks the app on idle timeout, after sleep and when the macOS screen
//! locks, and hears user activity anywhere in the window.

use super::Session;
use crate::{session::AutoLock, settings::Settings};
use dioxus::prelude::*;
use std::{
    cell::RefCell,
    rc::Rc,
    time::{Duration, Instant, SystemTime},
};
use vantly_platform::ScreenWatch;

/// How often the lock conditions are checked. Short, so the app is locked
/// within a second of waking or of the macOS screen locking; a check is two
/// clock reads.
const TICK: Duration = Duration::from_secs(1);

/// Reports user activity at most once per second: keys, clicks, scrolling and
/// mouse movement anywhere in the window, terminals included. Fixed text.
const ACTIVITY_SCRIPT: &str = r#"
let last = 0;
const ping = () => {
  const now = Date.now();
  if (now - last < 1000) return;
  last = now;
  dioxus.send(1);
};
for (const type of ["keydown", "pointerdown", "pointermove", "wheel"]) {
  document.addEventListener(type, ping, { capture: true, passive: true });
}
await new Promise(() => {});
"#;

/// Starts the lock checks; returns `record`, for activity the page does not
/// report (the unlock itself).
pub(super) fn use_autolock(
    mut session: Session,
    preferences: Signal<Settings>,
) -> impl Fn() + Clone + 'static {
    let autolock = use_hook(|| {
        Rc::new(RefCell::new(AutoLock::new(
            preferences.peek().lock.autolock(),
            Instant::now(),
            SystemTime::now(),
        )))
    });
    // A new idle limit from the settings applies at once.
    use_effect({
        let autolock = autolock.clone();
        move || {
            let minutes = preferences.read().lock.autolock();
            autolock.borrow_mut().set_minutes(minutes);
        }
    });
    let screen = use_hook(|| Rc::new(ScreenWatch::start()));

    // Locks on idle timeout, after sleep and when the screen locks.
    use_future({
        let autolock = autolock.clone();
        let screen = screen.clone();
        move || {
            let autolock = autolock.clone();
            let screen = screen.clone();
            async move {
                loop {
                    tokio::time::sleep(TICK).await;
                    let screen_locked = screen.take();
                    let expired = autolock
                        .borrow_mut()
                        .should_lock(Instant::now(), SystemTime::now());
                    if (screen_locked || expired) && session.peek().is_some() {
                        session.set(None);
                    }
                }
            }
        }
    });

    let record = {
        let autolock = autolock.clone();
        move || {
            autolock
                .borrow_mut()
                .activity(Instant::now(), SystemTime::now())
        }
    };
    // Activity is heard on the document in the capture phase: xterm.js stops
    // its keys from bubbling, so typing in a terminal would otherwise not
    // count and the app would lock mid-work.
    use_future({
        let record = record.clone();
        move || {
            let record = record.clone();
            async move {
                let mut page = document::eval(ACTIVITY_SCRIPT);
                while page.recv::<u8>().await.is_ok() {
                    record();
                }
            }
        }
    });
    record
}
