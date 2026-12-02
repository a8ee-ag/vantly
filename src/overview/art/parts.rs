//! Small pieces the pictures share.

use crate::{
    i18n::{Text, use_language},
    overview::pixel,
};
use dioxus::prelude::*;

const BAR_CELLS: usize = 10;

/// An "i" to the right of a picture; how to read it shows on hover or focus.
#[component]
pub(super) fn Info(text: Text) -> Element {
    let t = use_language();
    rsx! {
        span { class: "info", tabindex: 0, role: "note", aria_label: t.text(text),
            "i"
            span { class: "info-pop", {t.text(text)} }
        }
    }
}

#[component]
pub(super) fn PixelBar(percent: Option<f32>) -> Element {
    let on = pixel::lit(percent, BAR_CELLS);
    let level = pixel::level_class(percent);
    rsx! {
        span { class: "pbar",
            for i in 0..BAR_CELLS {
                span { key: "{i}", class: if i < on { "px on {level}" } else { "px" } }
            }
        }
    }
}
