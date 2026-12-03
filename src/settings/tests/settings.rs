use super::{
    AUTOLOCK_CHOICES, Language, LockSettings, OverviewArt, RainDensity, RainSpeed, Settings,
};
use crate::storage::JsonFile;

#[test]
fn language_follows_tag() {
    assert_eq!(Language::from_tag(Some("ru-RU")), Language::Russian);
    assert_eq!(Language::from_tag(Some("RU")), Language::Russian);
    assert_eq!(Language::from_tag(Some("en-US")), Language::English);
    assert_eq!(Language::from_tag(Some("de")), Language::English);
    assert_eq!(Language::from_tag(None), Language::English);
}

#[test]
fn chosen_language_wins_over_system() {
    let settings = Settings {
        language: Some(Language::English),
        theme: None,
        poll_seconds: None,
        ..Settings::default()
    };
    assert_eq!(settings.language(), Language::English);
}

#[test]
fn settings_round_trip_and_missing_file_is_default() {
    let dir = tempfile::tempdir().unwrap();
    let file = JsonFile::at(dir.path().join("settings.json"), 1);
    assert_eq!(file.load_value::<Settings>().unwrap(), Settings::default());
    let settings = Settings {
        language: Some(Language::Russian),
        theme: Some(super::Theme::Time),
        poll_seconds: Some(10),
        terminal: super::TerminalLayout {
            dock: super::Dock::Right,
            height: 300,
            width: 700,
        },
        accent: Some("#22a06b".into()),
        overview_art: OverviewArt::City,
        language_animation: Some(false),
        lock: LockSettings {
            rain: false,
            speed: RainSpeed::Fast,
            density: RainDensity::Sparse,
            easter_eggs: false,
            autolock_minutes: 0,
        },
        byte_view: super::ByteView::Stream,
        byte_inspector: Some(false),
        playbooks: Some(false),
    };
    file.save_value(&settings).unwrap();
    assert_eq!(file.load_value::<Settings>().unwrap(), settings);
}

#[test]
fn older_settings_file_without_theme_loads() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    std::fs::write(&path, r#"{"version":1,"value":{"language":"en"}}"#).unwrap();
    let settings = JsonFile::at(path, 1).load_value::<Settings>().unwrap();
    assert_eq!(settings.language, Some(Language::English));
    assert_eq!(settings.theme, None);
}

#[test]
fn poll_interval_defaults_and_rejects_odd_values() {
    let mut settings = Settings::default();
    assert_eq!(settings.poll_seconds(), 5);
    settings.poll_seconds = Some(30);
    assert_eq!(settings.poll_seconds(), 30);
    settings.poll_seconds = Some(1);
    assert_eq!(settings.poll_seconds(), 5);
}

#[test]
fn panel_size_goes_to_the_side_in_use_and_is_clamped() {
    use super::{Dock, PANEL_MAX, PANEL_MIN, TerminalLayout};
    let bottom = TerminalLayout::default();
    assert_eq!(bottom.dock, Dock::Bottom);
    let resized = bottom.resized(400);
    assert_eq!((resized.height, resized.width), (400, bottom.width));
    let right = TerminalLayout {
        dock: Dock::Right,
        ..bottom
    };
    assert_eq!(right.resized(10).width, PANEL_MIN);
    assert_eq!(right.resized(99_999).width, PANEL_MAX);
    let full = TerminalLayout {
        dock: Dock::Full,
        ..bottom
    };
    assert_eq!(full.resized(500), full);
}

#[test]
fn settings_without_terminal_layout_get_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    std::fs::write(
        &path,
        r#"{"version":1,"value":{"terminal":{"dock":"right"}}}"#,
    )
    .unwrap();
    let settings = JsonFile::at(path, 1).load_value::<Settings>().unwrap();
    assert_eq!(settings.terminal.dock, super::Dock::Right);
    assert_eq!(settings.terminal.height, 320);
}

#[test]
fn colors_are_strict_and_text_contrasts() {
    use super::{parse_color, text_on};
    assert_eq!(parse_color("#8B5CF6"), Some("#8b5cf6".into()));
    assert_eq!(parse_color("8b5cf6"), None);
    assert_eq!(parse_color("#8b5cf"), None);
    assert_eq!(parse_color("#fff; } body { x"), None);
    assert_eq!(text_on("#ffd400"), "#111111");
    assert_eq!(text_on("#1f2937"), "#ffffff");
    let settings = Settings {
        accent: Some("red; }".into()),
        ..Settings::default()
    };
    assert_eq!(settings.accent_css(), "");
    let settings = Settings {
        accent: Some("#22A06B".into()),
        ..Settings::default()
    };
    let css = settings.accent_css();
    assert!(css.contains("--accent: #22a06b;"));
    // The system-dark rule in app.css uses this selector; ours must too.
    assert!(css.contains(r#":root:not([data-theme="light"])"#));
    assert!(
        include_str!("../../../assets/app.css").contains(r#":root:not([data-theme="light"]) {"#)
    );
}

#[test]
fn overview_art_codes_round_trip_and_default_to_the_rack() {
    for art in OverviewArt::ALL {
        assert_eq!(OverviewArt::from_code(art.code()), Some(art));
    }
    assert_eq!(OverviewArt::from_code("bogus"), None);
    let old: Settings = serde_json::from_str("{}").unwrap();
    assert_eq!(old.overview_art, OverviewArt::Rack);
}

#[test]
fn the_theme_button_answer_maps_to_a_fixed_theme() {
    use super::{Theme, views::theme_from_code};
    assert_eq!(theme_from_code("dark"), Theme::Dark);
    assert_eq!(theme_from_code("light"), Theme::Light);
    // Anything unexpected falls back to light rather than failing.
    assert_eq!(theme_from_code(""), Theme::Light);
}

#[test]
fn the_language_animation_is_on_unless_switched_off() {
    let old: Settings = serde_json::from_str("{}").unwrap();
    assert!(old.language_animation());
    let off = Settings {
        language_animation: Some(false),
        lock: LockSettings {
            rain: false,
            speed: RainSpeed::Fast,
            density: RainDensity::Sparse,
            easter_eggs: false,
            autolock_minutes: 0,
        },
        ..Settings::default()
    };
    assert!(!off.language_animation());
}

#[test]
fn lock_screen_defaults_and_never() {
    let old: Settings = serde_json::from_str("{}").unwrap();
    assert_eq!(old.lock, LockSettings::default());
    assert!(old.lock.rain && old.lock.easter_eggs);
    assert_eq!(old.lock.autolock(), Some(15));
    let partial: Settings = serde_json::from_str(r#"{"lock":{"speed":"slow"}}"#).unwrap();
    assert_eq!(partial.lock.speed, RainSpeed::Slow);
    assert!(partial.lock.rain);
    let never = LockSettings {
        autolock_minutes: 0,
        ..LockSettings::default()
    };
    assert_eq!(never.autolock(), None);
    let odd = LockSettings {
        autolock_minutes: 7,
        ..LockSettings::default()
    };
    assert_eq!(odd.autolock(), Some(15));
    assert!(AUTOLOCK_CHOICES.contains(&0));
    assert!(RainSpeed::Slow.factor() < RainSpeed::Medium.factor());
    assert!(RainSpeed::Medium.factor() < RainSpeed::Fast.factor());
    assert_eq!(RainDensity::Normal.per_column(), 3);
    let renamed: Settings = serde_json::from_str(r#"{"lock":{"speed":"film"}}"#).unwrap();
    assert_eq!(renamed.lock.speed, RainSpeed::Medium);
}

#[test]
fn panel_sizes_from_the_file_are_clamped_on_load() {
    use super::{PANEL_MAX, PANEL_MIN, load_from};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    std::fs::write(
        &path,
        r#"{"version":1,"value":{"terminal":{"dock":"bottom","height":0,"width":999999}}}"#,
    )
    .unwrap();
    let settings = load_from(&JsonFile::at(path, 1)).unwrap();
    assert_eq!(settings.terminal.height, PANEL_MIN);
    assert_eq!(settings.terminal.width, PANEL_MAX);
}

#[test]
fn an_unreadable_settings_file_is_reported_and_never_overwritten() {
    use super::{load_from, save_to};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    let file = JsonFile::at(path.clone(), 1);
    for body in [r#"{"version":2,"value":{"language":"ru"}}"#, "{ damaged"] {
        std::fs::write(&path, body).unwrap();
        assert!(load_from(&file).is_err());
        assert!(save_to(&file, &Settings::default()).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), body);
    }
    // Once the file is gone (or fixed), saving works again.
    std::fs::remove_file(&path).unwrap();
    save_to(&file, &Settings::default()).unwrap();
    assert_eq!(load_from(&file).unwrap(), Settings::default());
}

#[test]
fn the_head_script_sets_the_saved_theme_before_the_first_paint() {
    use super::{Theme, views::theme_head};
    let dark = theme_head(Some(Theme::Dark));
    assert!(dark.starts_with("<script>") && dark.ends_with("</script>"));
    assert!(dark.contains(r#"const mode = "dark";"#));
    assert!(theme_head(None).contains(r#"const mode = "system";"#));
    assert!(theme_head(Some(Theme::Time)).contains(r#"const mode = "time";"#));
}

#[test]
fn the_playbooks_section_is_shown_until_hidden() {
    let old: Settings = serde_json::from_str("{}").unwrap();
    assert!(old.playbooks());
    let hidden = Settings {
        playbooks: Some(false),
        ..Settings::default()
    };
    assert!(!hidden.playbooks());
}
