//! A message: a catalog key with values, a counted noun, or raw text.

use crate::Text;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    /// A catalog template; `{name}` placeholders take the values.
    Text(Text, Vec<(&'static str, Message)>),
    /// A number with its noun in the right form: "2 копии", "2 copies".
    Count(u64, Plural),
    /// Shown as is: server output, names, library errors.
    Raw(String),
}

impl Message {
    pub fn raw(text: impl Into<String>) -> Self {
        Self::Raw(text.into())
    }

    /// Adds a value for `{name}`; the value is never read as a template.
    pub fn with(mut self, name: &'static str, value: impl Into<Message>) -> Self {
        if let Self::Text(_, values) = &mut self {
            values.push((name, value.into()));
        }
        self
    }
}

impl From<Text> for Message {
    fn from(text: Text) -> Self {
        Self::Text(text, Vec::new())
    }
}

impl From<String> for Message {
    fn from(text: String) -> Self {
        Self::Raw(text)
    }
}

impl From<&str> for Message {
    fn from(text: &str) -> Self {
        Self::Raw(text.to_owned())
    }
}

macro_rules! numbers {
    ($($ty:ty),*) => {$(
        impl From<$ty> for Message {
            fn from(value: $ty) -> Self {
                Self::Raw(value.to_string())
            }
        }
    )*};
}
numbers!(u16, u32, u64, usize);

/// Nouns that follow a number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plural {
    Copies,
}

impl Plural {
    /// Russian one / few / many, English one / other.
    pub(crate) fn forms(self) -> ([&'static str; 3], [&'static str; 2]) {
        match self {
            Self::Copies => (["копия", "копии", "копий"], ["copy", "copies"]),
        }
    }
}
