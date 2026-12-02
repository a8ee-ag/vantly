//! The overview pictures, drawn with CSS pixels: a server rack, a load
//! mosaic and a small city. Each server is clickable and has a tooltip.
//! Everything public is listed here; the files are private.

mod city;
mod mosaic;
mod parts;
mod rack;
mod unit;

use crate::settings::OverviewArt;
use city::City;
use dioxus::prelude::*;
use mosaic::Mosaic;
use rack::Rack;

pub use unit::{Unit, units};

/// The picture chosen in the settings.
#[component]
pub fn OverviewPicture(
    art: OverviewArt,
    units: ReadSignal<Vec<Unit>>,
    on_open: EventHandler<String>,
) -> Element {
    let units = units.read().clone();
    if units.is_empty() {
        return rsx! {};
    }
    match art {
        OverviewArt::Rack => rsx! { Rack { units, on_open } },
        OverviewArt::Mosaic => rsx! { Mosaic { units, on_open } },
        OverviewArt::City => rsx! { City { units, on_open } },
        OverviewArt::None => rsx! {},
    }
}
