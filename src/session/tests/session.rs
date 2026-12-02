use crate::session::AutoLock;
use std::time::{Duration, Instant, SystemTime};

#[test]
fn idle_timeout_locks() {
    let start = Instant::now();
    let wall = SystemTime::now();
    let mut lock = AutoLock::new(Some(15), start, wall);
    let step = |minutes: u64| Duration::from_secs(minutes * 60);
    // Ticks every minute, as the UI would, without input.
    for minute in 1..15 {
        assert!(!lock.should_lock(start + step(minute), wall + step(minute)));
    }
    assert!(lock.should_lock(start + step(15), wall + step(15)));
}

#[test]
fn activity_postpones_lock() {
    let start = Instant::now();
    let wall = SystemTime::now();
    let mut lock = AutoLock::new(Some(15), start, wall);
    let at = |s: u64| {
        (
            start + Duration::from_secs(s),
            wall + Duration::from_secs(s),
        )
    };
    for minute in 1..=14 {
        let (now, now_wall) = at(minute * 60);
        assert!(!lock.should_lock(now, now_wall));
    }
    let (now, now_wall) = at(14 * 60);
    lock.activity(now, now_wall);
    for minute in 15..=28 {
        let (now, now_wall) = at(minute * 60);
        assert!(!lock.should_lock(now, now_wall));
    }
}

#[test]
fn sleep_locks_even_when_short() {
    let start = Instant::now();
    let wall = SystemTime::now();
    let mut lock = AutoLock::new(Some(15), start, wall);
    // Monotonic clock moved 5 s, wall clock a minute: the Mac slept.
    assert!(lock.should_lock(
        start + Duration::from_secs(5),
        wall + Duration::from_secs(60)
    ));
}

#[test]
fn never_only_locks_on_sleep_and_a_new_limit_applies_at_once() {
    let start = Instant::now();
    let wall = SystemTime::now();
    let mut lock = AutoLock::new(None, start, wall);
    let hours = Duration::from_secs(10 * 3600);
    // Ten hours idle, ticking every second: no lock without a limit.
    let mut now = start;
    let mut now_wall = wall;
    for _ in 0..36 {
        now += hours / 36;
        now_wall += hours / 36;
        assert!(!lock.should_lock(now, now_wall));
    }
    // A limit set later counts the idle time already passed.
    lock.set_minutes(Some(5));
    assert!(lock.should_lock(now, now_wall));
    // Sleep locks even with no limit.
    let mut asleep = AutoLock::new(None, start, wall);
    assert!(asleep.should_lock(
        start + Duration::from_secs(5),
        wall + Duration::from_secs(60)
    ));
}
