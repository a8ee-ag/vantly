//! The first language in the user's macOS preferences, e.g. "ru-RU".

/// Read once per launch: the interface asks on every render until a language
/// is chosen, and macOS apps pick up a new preferred language on restart anyway.
pub fn preferred_language() -> Option<String> {
    static CACHED: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    CACHED.get_or_init(imp::preferred_language).clone()
}

#[cfg(target_os = "macos")]
mod imp {
    pub fn preferred_language() -> Option<String> {
        use objc2_foundation::NSLocale;
        NSLocale::preferredLanguages()
            .firstObject()
            .map(|tag| tag.to_string())
    }
}

#[cfg(not(target_os = "macos"))]
mod imp {
    pub fn preferred_language() -> Option<String> {
        None
    }
}
