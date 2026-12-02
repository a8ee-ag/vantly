//! Small choices with a fixed set of values: theme, overview picture, rain.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    Light,
    Dark,
    /// Light by day (07:00–19:00 local time), dark at night.
    Time,
}

impl Theme {
    /// The value the page script understands.
    pub fn code(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
            Self::Time => "time",
        }
    }
}

/// The picture above "Needs attention" in the overview.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OverviewArt {
    #[default]
    Rack,
    Mosaic,
    City,
    None,
}

impl OverviewArt {
    pub const ALL: [OverviewArt; 4] = [Self::Rack, Self::Mosaic, Self::City, Self::None];

    pub fn code(self) -> &'static str {
        match self {
            Self::Rack => "rack",
            Self::Mosaic => "mosaic",
            Self::City => "city",
            Self::None => "none",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|art| art.code() == code)
    }

    pub fn label(self) -> crate::i18n::Text {
        use crate::i18n::Text;
        match self {
            Self::Rack => Text::ArtRack,
            Self::Mosaic => Text::ArtMosaic,
            Self::City => Text::ArtCity,
            Self::None => Text::ArtNone,
        }
    }
}

/// How fast the lock screen rain falls; a factor on the base speed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RainSpeed {
    Slow,
    #[default]
    /// "film" in files written before the rename.
    #[serde(alias = "film")]
    Medium,
    Fast,
}

impl RainSpeed {
    pub const ALL: [RainSpeed; 3] = [Self::Slow, Self::Medium, Self::Fast];

    pub fn factor(self) -> f32 {
        match self {
            Self::Slow => 0.6,
            Self::Medium => 1.0,
            Self::Fast => 1.6,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::Slow => "slow",
            Self::Medium => "medium",
            Self::Fast => "fast",
        }
    }

    pub fn label(self) -> crate::i18n::Text {
        use crate::i18n::Text;
        match self {
            Self::Slow => Text::RainSlow,
            Self::Medium => Text::RainMedium,
            Self::Fast => Text::RainFast,
        }
    }
}

/// How many drops share a column of the lock screen rain.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RainDensity {
    Sparse,
    #[default]
    Normal,
    Dense,
}

impl RainDensity {
    pub const ALL: [RainDensity; 3] = [Self::Sparse, Self::Normal, Self::Dense];

    pub fn per_column(self) -> u32 {
        match self {
            Self::Sparse => 1,
            Self::Normal => 3,
            Self::Dense => 5,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::Sparse => "sparse",
            Self::Normal => "normal",
            Self::Dense => "dense",
        }
    }

    pub fn label(self) -> crate::i18n::Text {
        use crate::i18n::Text;
        match self {
            Self::Sparse => Text::RainSparse,
            Self::Normal => Text::RainNormal,
            Self::Dense => Text::RainDense,
        }
    }
}

/// The listener's byte window: one piece at a time, or the whole
/// conversation as one stream.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ByteView {
    #[default]
    Chunks,
    Stream,
}
