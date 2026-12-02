use super::*;
use crate::settings::{RainDensity, RainSpeed};

#[test]
fn options_carry_only_numbers_and_flags() {
    let script = lock(LockSettings {
        speed: RainSpeed::Fast,
        density: RainDensity::Dense,
        easter_eggs: false,
        ..LockSettings::default()
    });
    assert!(
        script.starts_with(
            "const options = { mode: \"loop\", speed: 1.6, perColumn: 5, eggs: false };"
        )
    );
    assert!(
        burst(true).starts_with(
            "const options = { mode: \"burst\", speed: 1, perColumn: 3, eggs: true };"
        )
    );
    assert!(burst(false).contains("eggs: false };"));
}

#[test]
fn the_burst_reads_the_eggs_flag() {
    // Both modes gate their words on the setting.
    assert!(ENGINE.contains("burst && options.eggs"));
    assert!(ENGINE.contains("!burst && options.eggs"));
}
