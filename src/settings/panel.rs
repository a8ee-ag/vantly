//! The terminal panel: where it sits and how large it is.

use serde::{Deserialize, Serialize};

/// Where the terminal panel sits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Dock {
    #[default]
    Bottom,
    Right,
    /// The whole area right of the sidebar.
    Full,
}

pub const PANEL_MIN: u32 = 120;
pub const PANEL_MAX: u32 = 4000;

/// Terminal panel position and its size in pixels for each side.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalLayout {
    #[serde(default)]
    pub dock: Dock,
    #[serde(default = "TerminalLayout::default_height")]
    pub height: u32,
    #[serde(default = "TerminalLayout::default_width")]
    pub width: u32,
}

impl Default for TerminalLayout {
    fn default() -> Self {
        Self {
            dock: Dock::Bottom,
            height: Self::default_height(),
            width: Self::default_width(),
        }
    }
}

impl TerminalLayout {
    fn default_height() -> u32 {
        320
    }

    fn default_width() -> u32 {
        560
    }

    /// Sizes inside `PANEL_MIN..=PANEL_MAX`: a hand-edited file can't make the
    /// panel vanish or cover the window.
    pub fn clamped(self) -> Self {
        Self {
            height: self.height.clamp(PANEL_MIN, PANEL_MAX),
            width: self.width.clamp(PANEL_MIN, PANEL_MAX),
            ..self
        }
    }

    /// The dragged size goes to the side in use; a full panel has none.
    pub fn resized(self, pixels: u32) -> Self {
        let pixels = pixels.clamp(PANEL_MIN, PANEL_MAX);
        match self.dock {
            Dock::Bottom => Self {
                height: pixels,
                ..self
            },
            Dock::Right => Self {
                width: pixels,
                ..self
            },
            Dock::Full => self,
        }
    }
}
