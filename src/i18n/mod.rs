//! Texts come from `vantly-i18n`; here is only the screens' hook for the
//! current language.

pub use vantly_i18n::{Language, Message, Plural, Text, interpolate, owned_message, placeholders};

/// The interface language for screens; follows the settings live.
pub fn use_language() -> Language {
    use dioxus::prelude::*;
    use_context::<Signal<crate::settings::Settings>>()
        .read()
        .language()
}
