use super::{
    parts::Info,
    unit::{Unit, short},
};
use crate::{i18n::Text, overview::pixel};
use dioxus::prelude::*;

#[component]
pub(super) fn City(units: Vec<Unit>, on_open: EventHandler<String>) -> Element {
    rsx! {
        div { class: "art city",
            div { class: "skyline",
                for unit in units {
                    {
                        let sample = unit.sample.clone();
                        let building = pixel::building(
                            sample.as_ref().and_then(|s| s.cpu_percent),
                            sample.as_ref().map(|s| s.memory_percent()),
                            sample.as_ref().map_or(0, |s| pixel::traffic(s.rx_per_sec, s.tx_per_sec)),
                        );
                        // Rows are drawn top-down; windows are stored bottom-up.
                        let rows: Vec<Vec<bool>> = building
                            .windows
                            .chunks(pixel::WINDOWS_PER_FLOOR as usize)
                            .rev()
                            .map(<[bool]>::to_vec)
                            .collect();
                        rsx! {
                            button {
                                key: "{unit.id}",
                                class: "building {unit.light.class()}",
                                title: "{unit.tooltip}",
                                onclick: {
                                    let id = unit.id.clone();
                                    move |_| on_open.call(id.clone())
                                },
                                span { class: "smoke",
                                    for i in 0..building.smoke {
                                        span { key: "{i}", class: "puff p{i}" }
                                    }
                                }
                                span { class: "antenna",
                                    span { class: "led {unit.light.class()}" }
                                }
                                span { class: if unit.production { "roof prod" } else { "roof" } }
                                span { class: "floors",
                                    for (f, row) in rows.into_iter().enumerate() {
                                        span { key: "{f}", class: "floor",
                                            for (w, on) in row.into_iter().enumerate() {
                                                span { key: "{w}", class: if on { "window on" } else { "window" } }
                                            }
                                        }
                                    }
                                }
                                span { class: "unit-name", "{short(&unit.name, 8)}" }
                            }
                        }
                    }
                }
            }
            Info { text: Text::ArtInfoCity }
        }
    }
}
