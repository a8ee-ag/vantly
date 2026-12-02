use super::{
    parts::{Info, PixelBar},
    unit::{NAME_CHARS, Unit, short},
};
use crate::{i18n::Text, overview::pixel};
use dioxus::prelude::*;

#[component]
pub(super) fn Rack(units: Vec<Unit>, on_open: EventHandler<String>) -> Element {
    rsx! {
        div { class: "art rack",
            div { class: "rack-frame",
                for unit in units {
                    {
                        let sample = unit.sample.clone();
                        let net = sample.as_ref().map_or(0, |s| pixel::traffic(s.rx_per_sec, s.tx_per_sec));
                        rsx! {
                            button {
                                key: "{unit.id}",
                                class: "rack-unit {unit.light.class()}",
                                title: "{unit.tooltip}",
                                onclick: {
                                    let id = unit.id.clone();
                                    move |_| on_open.call(id.clone())
                                },
                                span { class: if unit.production { "ear prod" } else { "ear" } }
                                span { class: "led {unit.light.class()}" }
                                span { class: "unit-name", "{short(&unit.name, NAME_CHARS)}" }
                                PixelBar { percent: sample.as_ref().and_then(|s| s.cpu_percent) }
                                PixelBar { percent: sample.as_ref().map(|s| s.memory_percent()) }
                                PixelBar { percent: sample.as_ref().and_then(|s| s.fullest_disk().map(|d| d.percent())) }
                                span { class: if sample.is_some() { "led net blink-{net}" } else { "led net" } }
                                span { class: "ear" }
                            }
                        }
                    }
                }
            }
            Info { text: Text::ArtInfoRack }
        }
    }
}
