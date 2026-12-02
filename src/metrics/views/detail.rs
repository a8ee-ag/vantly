use super::strip::{Meter, status_note};
use crate::{
    i18n::{Message, Text, use_language},
    metrics::{Sample, ServerMetrics, Status, chart, format},
    servers::{Server, fleet::Fleet},
    settings::Settings,
};
use dioxus::prelude::*;

/// A history line chart; `max` fixes the scale (percentages use 100).
#[component]
fn Chart(lines: Vec<(&'static str, Vec<Option<f64>>)>, capacity: usize, max: f64) -> Element {
    let width = capacity.saturating_sub(1).max(1);
    let height = chart::HEIGHT;
    rsx! {
        svg {
            class: "chart",
            view_box: "0 0 {width} {height}",
            preserve_aspect_ratio: "none",
            for (class, values) in lines.iter() {
                for points in chart::polylines(values, capacity, max) {
                    polyline { class: "{class}", points: "{points}" }
                }
            }
        }
    }
}

#[component]
fn Card(title: String, value: String, children: Element) -> Element {
    rsx! {
        div { class: "card",
            div { class: "card-head",
                span { class: "card-title", "{title}" }
                span { class: "card-value", "{value}" }
            }
            {children}
        }
    }
}

fn status_text(status: &Status) -> (&'static str, Text) {
    match status {
        Status::Live => ("live", Text::StatusLive),
        Status::Connecting => ("muted", Text::StatusConnecting),
        Status::HostUnknown => ("notice", Text::StatusHostUnknown),
        Status::HostChanged => ("error", Text::StatusHostChanged),
        Status::Failed(_) => ("error", Text::StatusOffline),
        Status::Halted(_) => ("error", Text::StatusHalted),
    }
}

/// The server page: charts for the last 10 minutes and every disk.
#[component]
pub fn ServerDetail(
    server: Server,
    metrics: Option<ServerMetrics>,
    on_back: EventHandler<()>,
    on_check: EventHandler<()>,
    on_terminal: EventHandler<()>,
) -> Element {
    let t = use_language();
    let interval = use_context::<Signal<Settings>>()
        .read()
        .poll_interval()
        .as_secs();
    let fleet: Fleet = use_context();
    let metrics = metrics.unwrap_or_default();
    let (status_class, status_label) = status_text(&metrics.status);
    let note = status_note(t, &metrics.status);
    let latest: Option<Sample> = metrics.latest().cloned();
    let history = &metrics.history;
    let capacity = history.capacity();
    let cpu = history.series(|s| s.cpu_percent.map(f64::from));
    let memory = history.series(|s| Some(f64::from(s.memory_percent())));
    let rx = history.series(|s| s.rx_per_sec);
    let tx = history.series(|s| s.tx_per_sec);
    let traffic_max = chart::auto_max(&[&rx, &tx], 1024.0);
    let traffic_scale = format::rate(t, Some(traffic_max));

    rsx! {
        section { class: "servers detail",
            div { class: "section-head",
                div { class: "detail-title",
                    button { onclick: move |_| on_back.call(()), {t.text(Text::BackToServers)} }
                    h2 { "{server.name}" }
                    if server.production {
                        span { class: "badge prod", {t.text(Text::ProdBadge)} }
                    }
                    span { class: "status {status_class}", {t.text(status_label)} }
                }
                div { class: "detail-actions",
                    if server.key_id.is_some() {
                        button { onclick: move |_| on_terminal.call(()), {t.text(Text::Terminal)} }
                    }
                    button { onclick: move |_| on_check.call(()), {t.text(Text::Check)} }
                }
            }
            p { class: "muted small detail-facts",
                "{server.user}@{server.host}:{server.port}"
                if let Some(system) = metrics.system.as_ref() {
                    " · {system}"
                }
                if let Some(sample) = latest.as_ref() {
                    {format!(" · {} {}", t.text(Text::UpFor), format::uptime(t, sample.uptime_secs))}
                }
            }
            if let Some((class, text)) = note {
                p { class: "small {class}", role: "status", "{text}" }
            }
            if matches!(metrics.status, Status::Halted(_)) {
                button {
                    class: "retry",
                    onclick: {
                        let id = server.id.clone();
                        move |_| fleet.retry(&id)
                    },
                    {t.text(Text::Retry)}
                }
            }
            if server.key_id.is_none() {
                p { class: "notice small", {t.text(Text::ChooseKeyForMetrics)} }
            }
            if let Some(sample) = latest {
                div { class: "cards",
                    Card {
                        title: t.text(Text::CardCpu),
                        value: format::percent(sample.cpu_percent),
                        Chart { lines: vec![("line cpu", cpu)], capacity, max: 100.0 }
                        p { class: "muted small",
                            {t.render(&Message::from(Text::CpuFacts)
                                .with("cores", sample.cpus)
                                .with("load", format!("{:.2} / {:.2} / {:.2}", sample.load[0], sample.load[1], sample.load[2])))}
                        }
                    }
                    Card {
                        title: t.text(Text::CardMemory),
                        value: format::percent(Some(sample.memory_percent())),
                        Chart { lines: vec![("line memory", memory)], capacity, max: 100.0 }
                        p { class: "muted small",
                            {
                                let used = sample.memory.total_kb.saturating_sub(sample.memory.available_kb);
                                t.render(&Message::from(Text::UsedOf)
                                    .with("used", format::kilobytes(t, used))
                                    .with("total", format::kilobytes(t, sample.memory.total_kb)))
                            }
                            if sample.memory.swap_total_kb > 0 {
                                {format!(" · {}", t.render(&Message::from(Text::MemorySwap).with(
                                    "usage",
                                    Message::from(Text::UsedOf)
                                        .with("used", format::percent(Some(sample.swap_percent())))
                                        .with("total", format::kilobytes(t, sample.memory.swap_total_kb)),
                                )))}
                            }
                        }
                    }
                    Card {
                        title: t.text(Text::CardNetwork),
                        value: format!("↓ {} ↑ {}", format::rate(t, sample.rx_per_sec), format::rate(t, sample.tx_per_sec)),
                        Chart { lines: vec![("line rx", rx), ("line tx", tx)], capacity, max: traffic_max }
                        p { class: "muted small",
                            span { class: "legend rx", {t.text(Text::NetIn)} }
                            " "
                            span { class: "legend tx", {t.text(Text::NetOut)} }
                            {t.render(&Message::from(Text::ScaleUpTo).with("max", traffic_scale.as_str()))}
                        }
                    }
                    Card {
                        title: t.text(Text::CardDisks),
                        value: sample.fullest_disk().map(|d| format::percent(Some(d.percent()))).unwrap_or_else(|| "—".into()),
                        if sample.disks.is_empty() {
                            p { class: "muted small", {t.text(Text::NoDisks)} }
                        }
                        ul { class: "disks",
                            for disk in sample.disks.iter() {
                                li { key: "{disk.device}",
                                    div { class: "disk-head",
                                        span { class: "disk-mount", "{disk.mount}" }
                                        span { class: "muted small",
                                            {t.render(&Message::from(Text::UsedOf)
                                                .with("used", format::kilobytes(t, disk.used_kb))
                                                .with("total", format::kilobytes(t, disk.total_kb())))}
                                        }
                                    }
                                    Meter { label: "", value: Some(disk.percent()) }
                                    span { class: "muted small", "{disk.device}" }
                                }
                            }
                        }
                    }
                }
                p { class: "muted small", {t.render(&Message::from(Text::ChartsNote).with("secs", interval))} }
            } else if server.key_id.is_some() && metrics.status == Status::Connecting {
                p { class: "muted", {t.text(Text::WaitingFirstData)} }
            }
        }
    }
}
