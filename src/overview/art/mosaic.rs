use super::{
    parts::Info,
    unit::{MOSAIC_COLUMNS, NAME_CHARS, Unit, short},
};
use crate::i18n::{Text, use_language};
use dioxus::prelude::*;

#[component]
pub(super) fn Mosaic(units: Vec<Unit>, on_open: EventHandler<String>) -> Element {
    let t = use_language();
    rsx! {
        div { class: "art mosaic",
            div { class: "art-body",
            for unit in units {
                {
                    let cells = unit.cells.clone();
                    rsx! {
                        button {
                            key: "{unit.id}",
                            class: "mosaic-row",
                            title: "{unit.tooltip}",
                            onclick: {
                                let id = unit.id.clone();
                                move |_| on_open.call(id.clone())
                            },
                            span { class: "led {unit.light.class()}" }
                            span { class: "unit-name", "{short(&unit.name, NAME_CHARS)}" }
                            span {
                                class: "mosaic-cells",
                                style: "grid-template-columns: repeat({MOSAIC_COLUMNS}, minmax(0, 1fr))",
                                for (i, cell) in cells.into_iter().enumerate() {
                                    span { key: "{i}", class: "px {cell.class()}" }
                                }
                            }
                        }
                    }
                }
            }
            // Same columns as a row, so the labels sit exactly under the cells.
            div { class: "mosaic-row mosaic-axis muted small",
                span { class: "led ghost" }
                span { class: "unit-name" }
                span { class: "axis-span",
                    span { {t.text(Text::ArtAgo)} }
                    span { {t.text(Text::ArtNow)} }
                }
            }
            }
            Info { text: Text::ArtInfoMosaic }
        }
    }
}
