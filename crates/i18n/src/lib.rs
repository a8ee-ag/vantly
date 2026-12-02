//! Bundled Russian and English text. What comes from a server (command
//! output, Docker's own errors), names and library messages are shown as they
//! are.
//!
//! Errors and statuses travel as `Message`: a catalog key plus values. The
//! text is made only when shown, so a message built on a background thread
//! follows a later language switch.
//!
//! Everything public is listed here; the modules themselves are private.

#![forbid(unsafe_code)]

/// Declares `Text` and its translations from one list.
macro_rules! catalog {
    ($($key:ident => $ru:literal, $en:literal;)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Text {
            $($key,)*
        }

        impl Text {
            pub const ALL: &[Text] = &[$(Text::$key,)*];

            /// (Russian, English).
            pub fn translations(self) -> (&'static str, &'static str) {
                match self {
                    $(Self::$key => ($ru, $en),)*
                }
            }
        }
    };
}

mod catalog;
mod errors;
mod language;
mod message;
mod template;

pub use catalog::Text;
pub use language::Language;
pub use message::{Message, Plural};
pub use template::{interpolate, placeholders};

/// `From<E> for Message` through the `From<&E>` that holds the `match`.
#[macro_export]
macro_rules! owned_message {
    ($($ty:ty),*) => {$(
        impl From<$ty> for $crate::Message {
            fn from(error: $ty) -> Self {
                Self::from(&error)
            }
        }
    )*};
}

#[cfg(test)]
#[path = "tests/i18n.rs"]
mod tests;
