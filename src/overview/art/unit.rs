//! What the pictures know about each server, built once per change.

use crate::{
    i18n::{Language, Message, Text},
    metrics::{Sample, ServerMetrics, format},
    overview::{
        Issue,
        pixel::{self, Light},
    },
    servers::Server,
    settings::OverviewArt,
};
use std::collections::HashMap;

/// Ten seconds per column over 10 minutes.
pub(super) const MOSAIC_COLUMNS: usize = 60;
pub(super) const NAME_CHARS: usize = 12;

/// What every picture needs about one server: the latest sample and, for
/// the mosaic, its cells, never the whole history. Built in a memo by the
/// overview, so the picture redraws only when one of these changes.
#[derive(Clone, PartialEq)]
pub struct Unit {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) production: bool,
    pub(super) light: Light,
    /// Only while the server is live: old numbers would look current.
    pub(super) sample: Option<Sample>,
    /// Mosaic only; empty for the other pictures.
    pub(super) cells: Vec<pixel::Cell>,
    pub(super) tooltip: String,
}

pub(super) fn short(name: &str, chars: usize) -> String {
    if name.chars().count() <= chars {
        name.to_owned()
    } else {
        let mut cut: String = name.chars().take(chars.saturating_sub(1)).collect();
        cut.push('…');
        cut
    }
}

fn tooltip(t: Language, name: &str, state: Option<&Message>, sample: Option<&Sample>) -> String {
    match (state, sample) {
        (None, Some(sample)) => t.render(
            &Message::from(Text::ArtTooltip)
                .with("name", name)
                .with("cpu", format::percent(sample.cpu_percent))
                .with("ram", format::percent(Some(sample.memory_percent())))
                .with(
                    "disk",
                    format::percent(sample.fullest_disk().map(|d| d.percent())),
                ),
        ),
        (state, _) => t.render(
            &Message::from(Text::ArtTooltipState)
                .with("name", name)
                .with(
                    "state",
                    state
                        .cloned()
                        .unwrap_or_else(|| Text::StatusConnecting.into()),
                ),
        ),
    }
}

/// The picture's units; empty when the picture is off.
pub fn units(
    t: Language,
    art: OverviewArt,
    servers: &[Server],
    board: &HashMap<String, ServerMetrics>,
    issues: &[Issue],
) -> Vec<Unit> {
    if art == OverviewArt::None {
        return Vec::new();
    }
    servers
        .iter()
        .map(|server| {
            let metrics = board.get(&server.id);
            let light = pixel::light(&server.id, metrics, issues);
            let state = pixel::state(server, metrics, issues);
            let sample = metrics
                .filter(|_| state.is_none())
                .and_then(|m| m.latest().cloned());
            let cells = match (metrics, art) {
                (Some(metrics), OverviewArt::Mosaic) if light != Light::Idle => {
                    pixel::mosaic_row(&metrics.history, MOSAIC_COLUMNS)
                }
                (_, OverviewArt::Mosaic) => vec![pixel::Cell::Empty; MOSAIC_COLUMNS],
                _ => Vec::new(),
            };
            Unit {
                id: server.id.clone(),
                name: server.name.clone(),
                production: server.production,
                tooltip: tooltip(t, &server.name, state.as_ref(), sample.as_ref()),
                light,
                sample,
                cells,
            }
        })
        .collect()
}
