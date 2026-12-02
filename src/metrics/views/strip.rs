use crate::{
    i18n::{Language, Message, Text, use_language},
    metrics::{
        ServerMetrics, Status,
        format::{self, Level},
    },
};
use dioxus::prelude::*;

/// One labelled usage bar.
#[component]
pub(super) fn Meter(label: String, value: Option<f32>) -> Element {
    let level = Level::of(value.unwrap_or(0.0)).class();
    let width = value.unwrap_or(0.0).clamp(0.0, 100.0);
    rsx! {
        span { class: "meter {level}",
            span { class: "meter-label", "{label}" }
            span { class: "meter-bar",
                span { class: "meter-fill", style: "width: {width:.0}%" }
            }
            span { class: "meter-value", "{format::percent(value)}" }
        }
    }
}

/// Status line for a server without fresh numbers.
pub(super) fn status_note(t: Language, status: &Status) -> Option<(&'static str, String)> {
    match status {
        Status::Live => None,
        Status::Connecting => Some(("muted", t.text(Text::StatusConnecting).into())),
        Status::HostUnknown => Some(("notice", t.text(Text::IssueHostUnknown).into())),
        Status::HostChanged => Some(("error", t.text(Text::IssueHostChanged).into())),
        Status::Failed(message) => Some((
            "error",
            t.render(&Message::from(Text::RetrySoon).with("reason", message.clone())),
        )),
        Status::Halted(message) => Some((
            "error",
            t.render(&Message::from(Text::RetryHalted).with("reason", message.clone())),
        )),
    }
}

/// The list row's live numbers: CPU, memory and the fullest disk.
#[component]
pub fn MetricsStrip(metrics: Option<ServerMetrics>) -> Element {
    let t = use_language();
    let Some(metrics) = metrics else {
        return rsx! {};
    };
    let note = status_note(t, &metrics.status);
    let latest = metrics.latest().cloned();
    rsx! {
        div { class: "metrics-strip",
            if let Some(sample) = latest {
                Meter { label: "CPU", value: sample.cpu_percent }
                Meter { label: "RAM", value: Some(sample.memory_percent()) }
                if let Some(disk) = sample.fullest_disk() {
                    Meter { label: t.text(Text::MeterDisk), value: Some(disk.percent()) }
                }
            }
            if let Some((class, text)) = note {
                span { class: "small {class}", "{text}" }
            }
        }
    }
}
