use crate::{
    metrics::{Disk, History, Memory, Sample, ServerMetrics, Update, history_len},
    overview::{
        Issue, Severity,
        pixel::{
            Cell, FLOORS_MAX, FLOORS_MIN, Light, building, light, lit, mosaic_row, state, traffic,
        },
    },
    servers::Server,
    ssh::SshError,
};
use std::time::Duration;
use vantly_i18n::{Message, Text};

fn sample(cpu: Option<f32>, memory_used: u64) -> Sample {
    Sample {
        cpu_percent: cpu,
        cpus: 1,
        memory: Memory {
            total_kb: 100,
            available_kb: 100 - memory_used,
            swap_total_kb: 0,
            swap_free_kb: 0,
        },
        load: [0.0; 3],
        uptime_secs: 0,
        rx_per_sec: None,
        tx_per_sec: None,
        disks: vec![Disk {
            device: "/dev/sda".into(),
            mount: "/".into(),
            used_kb: 10,
            available_kb: 90,
        }],
    }
}

fn issue(id: &str, severity: Severity) -> Issue {
    Issue {
        server_id: id.into(),
        server: id.into(),
        severity,
        text: vantly_i18n::Message::raw("x"),
        retry: false,
    }
}

#[test]
fn the_light_agrees_with_the_attention_list() {
    let mut live = ServerMetrics::default();
    live.apply(Update::Online {
        system: String::new(),
    });
    let issues = [
        issue("a", Severity::Warning),
        issue("a", Severity::Critical),
    ];
    assert_eq!(light("a", Some(&live), &issues), Light::Crit);
    assert_eq!(light("b", Some(&live), &issues), Light::Ok);
    let mut down = ServerMetrics::default();
    down.apply(Update::Failed("x".into()));
    assert_eq!(light("a", Some(&down), &issues), Light::Offline);
    // Connecting, or never watched.
    assert_eq!(
        light("b", Some(&ServerMetrics::default()), &[]),
        Light::Idle
    );
    assert_eq!(light("b", None, &[]), Light::Idle);
    // No key: no metrics, but the attention list warns.
    assert_eq!(
        light("c", None, &[issue("c", Severity::Warning)]),
        Light::Warn
    );
}

#[test]
fn bars_light_at_least_one_cell_for_any_load() {
    assert_eq!(lit(None, 10), 0);
    assert_eq!(lit(Some(0.0), 10), 0);
    assert_eq!(lit(Some(0.5), 10), 1);
    assert_eq!(lit(Some(54.0), 10), 5);
    assert_eq!(lit(Some(100.0), 10), 10);
    assert_eq!(lit(Some(250.0), 10), 10);
    // A bar with no cells lights nothing instead of panicking.
    assert_eq!(lit(Some(50.0), 0), 0);
    assert_eq!(lit(Some(f32::NAN), 10), 0);
}

fn server(id: &str, key: Option<&str>) -> Server {
    Server {
        id: id.into(),
        name: id.into(),
        host: "10.0.0.1".into(),
        port: 22,
        user: "root".into(),
        production: false,
        key_id: key.map(Into::into),
        host_key: None,
        groups: Vec::new(),
    }
}

/// A changed host key is an alarm on the list; the lamp says the same, and
/// the tooltip names it instead of "offline".
#[test]
fn a_changed_host_key_is_critical_not_offline() {
    let mut changed = ServerMetrics::default();
    changed.apply(Update::HostKey(SshError::HostChanged {
        expected: "a".into(),
        actual: "b".into(),
    }));
    let issues = [issue("a", Severity::Critical)];
    assert_eq!(light("a", Some(&changed), &issues), Light::Crit);
    assert_eq!(
        state(&server("a", Some("k")), Some(&changed), &issues),
        Some(Message::from(Text::StatusHostChanged))
    );
}

#[test]
fn the_tooltip_says_why_there_are_no_numbers() {
    // No key: not "connecting", it never will.
    let no_key = Issue {
        text: Text::IssueNoKey.into(),
        ..issue("a", Severity::Warning)
    };
    assert_eq!(
        state(&server("a", None), None, std::slice::from_ref(&no_key)),
        Some(Message::from(Text::IssueNoKey))
    );
    assert_eq!(
        state(&server("a", None), None, &[]),
        Some(Message::from(Text::IssueNoKey))
    );
    assert_eq!(
        state(&server("b", Some("k")), None, &[]),
        Some(Message::from(Text::StatusConnecting))
    );
    let mut live = ServerMetrics::default();
    live.apply(Update::Online {
        system: String::new(),
    });
    assert_eq!(
        state(&server("b", Some("k")), Some(&live), &[]),
        Some(Message::from(Text::StatusLive))
    );
    live.apply(Update::Sample(sample(Some(10.0), 10)));
    assert_eq!(state(&server("b", Some("k")), Some(&live), &[]), None);
    // A lost server keeps its old numbers in the history, but not in the tooltip.
    live.apply(Update::Failed("x".into()));
    assert_eq!(
        state(&server("b", Some("k")), Some(&live), &[]),
        Some(Message::from(Text::StatusOffline))
    );
}

#[test]
fn traffic_has_four_steps() {
    assert_eq!(traffic(None, None), 0);
    assert_eq!(traffic(Some(1024.0), Some(1024.0)), 0);
    assert_eq!(traffic(Some(100_000.0), None), 1);
    assert_eq!(traffic(Some(1_000_000.0), Some(1_000_000.0)), 2);
    assert_eq!(traffic(Some(50_000_000.0), None), 3);
}

#[test]
fn mosaic_cells_follow_the_thresholds() {
    assert_eq!(Cell::of(None), Cell::Empty);
    assert_eq!(Cell::of(Some(5.0)), Cell::Shade(0));
    assert_eq!(Cell::of(Some(45.0)), Cell::Shade(2));
    assert_eq!(Cell::of(Some(79.0)), Cell::Shade(3));
    assert_eq!(Cell::of(Some(85.0)), Cell::Warn);
    assert_eq!(Cell::of(Some(95.0)), Cell::Crit);
}

#[test]
fn a_young_history_fills_the_mosaic_from_the_right() {
    let mut history = History::new(history_len(Duration::from_secs(15)));
    assert_eq!(history.capacity(), 40);
    // Ten samples: the last ten of forty columns; the worse of CPU and RAM.
    for i in 0..10 {
        let cpu = if i == 9 { Some(95.0) } else { Some(10.0) };
        history.push(sample(cpu, 30));
    }
    let row = mosaic_row(&history, 40);
    assert_eq!(row.len(), 40);
    assert!(row[..30].iter().all(|c| *c == Cell::Empty));
    assert_eq!(row[30], Cell::Shade(1));
    assert_eq!(row[39], Cell::Crit);
    // Fewer columns than samples: a column keeps its worst moment. All ten
    // samples are the newest quarter of the window, so they share a column.
    let row = mosaic_row(&history, 4);
    assert_eq!(row, [Cell::Empty, Cell::Empty, Cell::Empty, Cell::Crit]);
}

#[test]
fn buildings_grow_with_cpu_and_light_windows_with_memory() {
    let idle = building(None, None, 0);
    assert_eq!(idle.floors, FLOORS_MIN);
    assert!(idle.windows.iter().all(|w| !w));

    let busy = building(Some(100.0), Some(50.0), 7);
    assert_eq!(busy.floors, FLOORS_MAX);
    assert_eq!(busy.windows.len(), (FLOORS_MAX * 2) as usize);
    assert_eq!(busy.windows.iter().filter(|w| **w).count(), 10);
    // Spread out, not stacked at the bottom.
    assert!(busy.windows[..10].iter().any(|w| !w));
    assert_eq!(busy.smoke, 3);
}
