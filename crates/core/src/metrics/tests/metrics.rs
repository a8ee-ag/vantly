use crate::metrics::Reading;
use crate::{
    metrics::{
        CpuTimes, Disk, History, Monitor, ReadingError, ServerMetrics, Status, Tracker, Traffic,
        Update, chart,
        format::{self, Level},
        parse,
    },
    servers::Server,
    ssh::SshError,
};
use std::time::Duration;
use vantly_i18n::Language;

pub const OUTPUT: &str = include_str!("proc_output.txt");

#[test]
fn proc_output_is_parsed() {
    let reading = parse(OUTPUT).unwrap();
    assert_eq!(
        reading.cpu,
        CpuTimes {
            busy: 160,
            idle: 840
        }
    );
    assert_eq!(reading.cpus, 4);
    assert_eq!(reading.memory.total_kb, 8_000_000);
    assert_eq!(reading.memory.available_kb, 6_000_000);
    assert_eq!(reading.memory.swap_free_kb, 1_500_000);
    assert_eq!(reading.load, [0.52, 0.40, 0.31]);
    assert_eq!(reading.uptime_secs, 93_784);
    // Only device-backed interfaces: no loopback, bond, VLAN, bridge or veth.
    let names: Vec<&str> = reading.interfaces.iter().map(|i| i.name.as_str()).collect();
    assert_eq!(names, ["eth0", "ens4"]);
    assert_eq!((reading.rx_bytes(), reading.tx_bytes()), (1500, 2100));
    // Real filesystems only, each device once; mount points may contain
    // spaces; ZFS datasets add up to one row per pool.
    assert_eq!(
        reading.disks,
        vec![
            Disk {
                device: "/dev/sda1".into(),
                mount: "/".into(),
                used_kb: 40_000_000,
                available_kb: 10_000_000,
            },
            Disk {
                device: "/dev/sdb1".into(),
                mount: "/mnt/data volume".into(),
                used_kb: 10_000_000,
                available_kb: 90_000_000,
            },
            Disk {
                device: "tank".into(),
                mount: "/tank".into(),
                used_kb: 21_000_000,
                available_kb: 29_000_000,
            },
        ]
    );
    assert_eq!(reading.disks[0].percent(), 80.0);
}

/// Without `/sys` (or with only virtual interfaces) the names decide: bonds,
/// VLANs and bridges carry traffic already counted on their members.
#[test]
fn without_device_list_virtual_interfaces_are_skipped_by_name() {
    let output = OUTPUT.replace("@@phys\neth0\nens4\n", "@@phys\n");
    let reading = parse(&output).unwrap();
    let names: Vec<&str> = reading.interfaces.iter().map(|i| i.name.as_str()).collect();
    assert_eq!(names, ["eth0", "ens4"]);
}

/// busybox `df` without `-T`: only `/dev/*` devices are known to be disks.
#[test]
fn df_without_types_keeps_block_devices() {
    let start = OUTPUT.find("@@df\n").unwrap();
    let output = format!(
        "{}@@df\n{}",
        &OUTPUT[..start],
        "Filesystem     1024-blocks     Used Available Capacity Mounted on\n\
         tmpfs               800000     1000    799000       1% /run\n\
         /dev/sda1         50000000 40000000  10000000      80% /\n\
         /dev/loop0           60000    60000         0     100% /snap/core/1\n\
         tank              30000000  1000000  29000000       4% /tank\n"
    );
    let reading = parse(&output).unwrap();
    let devices: Vec<&str> = reading.disks.iter().map(|d| d.device.as_str()).collect();
    assert_eq!(devices, ["/dev/sda1"]);
}

/// A hostile server's numbers must not panic the parser (debug) or wrap
/// around into nonsense (release).
#[test]
fn huge_numbers_saturate_instead_of_overflowing() {
    let max = u64::MAX;
    let output = OUTPUT
        .replace(
            "cpu  100 10 50 800 40 0 0 0 0 0",
            &format!("cpu  {max} {max} {max} {max} {max} 0 0 0 0 0"),
        )
        .replace("MemAvailable:    6000000 kB\n", "")
        .replace("MemFree:         1000000 kB", &format!("MemFree: {max} kB"))
        .replace("Buffers:          100000 kB", &format!("Buffers: {max} kB"))
        .replace("93784.12 300000.00", "inf 0")
        .replace(
            "tank/backups   zfs         49000000 20000000  29000000",
            &format!("tank/backups   zfs  {max} {max} {max}"),
        );
    let reading = parse(&output).unwrap();
    assert_eq!(reading.cpu.idle, max);
    assert_eq!(reading.memory.available_kb, reading.memory.total_kb);
    assert_eq!(reading.uptime_secs, 0);
    let tank = reading.disks.iter().find(|d| d.device == "tank").unwrap();
    assert_eq!(tank.total_kb(), max);

    let mut tracker = Tracker::default();
    let mut first = reading.clone();
    first.cpu = CpuTimes { busy: 0, idle: 0 };
    tracker.next(first, Duration::ZERO);
    // busy + idle would overflow: no rate instead of a panic.
    let sample = tracker.next(
        Reading {
            cpu: CpuTimes {
                busy: max,
                idle: max,
            },
            ..reading
        },
        Duration::from_secs(1),
    );
    assert_eq!(sample.cpu_percent, None);
}

#[test]
fn non_finite_load_is_rejected() {
    for bad in ["nan 0.40 0.31", "0.52 inf 0.31", "0.52 0.40 -1"] {
        let output = OUTPUT.replace("0.52 0.40 0.31", bad);
        assert_eq!(
            parse(&output),
            Err(ReadingError::Malformed("load")),
            "{bad}"
        );
    }
}

fn traffic(name: &str, rx_bytes: u64, tx_bytes: u64) -> Traffic {
    Traffic {
        name: name.into(),
        rx_bytes,
        tx_bytes,
    }
}

/// An interface that appears (a VPN up, a hot-plugged NIC) brings its whole
/// lifetime counter; that is not traffic of the last few seconds.
#[test]
fn a_new_interface_is_not_a_traffic_spike() {
    let mut first = parse(OUTPUT).unwrap();
    first.interfaces = vec![traffic("eth0", 1000, 1000)];
    let mut second = first.clone();
    second.interfaces = vec![
        traffic("eth0", 4000, 1600),
        traffic("eth1", u64::MAX / 2, u64::MAX / 2),
    ];
    let mut tracker = Tracker::default();
    tracker.next(first, Duration::ZERO);
    let sample = tracker.next(second.clone(), Duration::from_secs(3));
    assert_eq!(sample.rx_per_sec, Some(1000.0));
    assert_eq!(sample.tx_per_sec, Some(200.0));
    // From the next reading on, the new interface counts.
    let mut third = second;
    third.interfaces[1].rx_bytes += 300;
    let sample = tracker.next(third, Duration::from_secs(3));
    assert_eq!(sample.rx_per_sec, Some(100.0));
}

/// Stopping must be heard even while the keychain does not answer: the
/// monitor thread ends (and drops its report) right after the drop.
#[test]
fn a_hung_key_source_does_not_block_stopping() {
    let (_release, hang) = std::sync::mpsc::channel::<()>();
    let (sender, updates) = std::sync::mpsc::channel();
    let server = Server {
        id: "s".into(),
        name: "s".into(),
        host: "127.0.0.1".into(),
        port: 1,
        user: "root".into(),
        production: false,
        key_id: Some("k".into()),
        host_key: None,
        groups: Vec::new(),
    };
    let monitor = Monitor::start(
        server,
        Box::new(move || {
            let _ = hang.recv();
            Err("never".into())
        }),
        Duration::from_secs(5),
        Box::new(move |update| {
            let _ = sender.send(update);
        }),
    );
    assert_eq!(
        updates.recv_timeout(Duration::from_secs(5)),
        Ok(Update::Connecting)
    );
    drop(monitor);
    assert_eq!(
        updates.recv_timeout(Duration::from_secs(5)),
        Err(std::sync::mpsc::RecvTimeoutError::Disconnected)
    );
}

#[test]
fn old_kernels_without_memavailable_still_work() {
    let output = OUTPUT.replace("MemAvailable:    6000000 kB\n", "");
    let reading = parse(&output).unwrap();
    assert_eq!(reading.memory.available_kb, 3_100_000);
}

/// A server at the edge of OOM: no memory left for new work. That is a real
/// zero, not a missing field, and must not be estimated away from the cache.
#[test]
fn zero_available_memory_is_reported_as_zero() {
    let output = OUTPUT.replace("MemAvailable:    6000000 kB", "MemAvailable:          0 kB");
    let reading = parse(&output).unwrap();
    assert_eq!(reading.memory.available_kb, 0);
    assert_eq!(
        super::reading::percent(
            reading.memory.total_kb - reading.memory.available_kb,
            reading.memory.total_kb
        ),
        100.0
    );
}

#[test]
fn servers_without_proc_are_reported() {
    let output = "@@stat\n@@cpus\n0\n@@mem\n@@load\n@@uptime\n@@net\n@@df\n";
    assert_eq!(parse(output), Err(ReadingError::NotLinux));
    assert!(matches!(parse("garbage"), Err(ReadingError::Malformed(_))));
}

#[test]
fn rates_need_two_readings() {
    let first = parse(OUTPUT).unwrap();
    let mut second = first.clone();
    second.cpu = CpuTimes {
        busy: first.cpu.busy + 25,
        idle: first.cpu.idle + 75,
    };
    second.interfaces[0].rx_bytes += 3000;
    second.interfaces[0].tx_bytes += 600;

    let mut tracker = Tracker::default();
    let sample = tracker.next(first.clone(), Duration::ZERO);
    assert_eq!(sample.cpu_percent, None);
    assert_eq!(sample.rx_per_sec, None);
    assert_eq!(sample.memory_percent(), 25.0);
    assert_eq!(sample.swap_percent(), 25.0);
    assert_eq!(sample.fullest_disk().unwrap().device, "/dev/sda1");

    let sample = tracker.next(second, Duration::from_secs(3));
    assert_eq!(sample.cpu_percent, Some(25.0));
    assert_eq!(sample.rx_per_sec, Some(1000.0));
    assert_eq!(sample.tx_per_sec, Some(200.0));

    // Counters going back (a reboot) give no rate instead of nonsense.
    let sample = tracker.next(first, Duration::from_secs(3));
    assert_eq!(sample.cpu_percent, None);
    assert_eq!(sample.rx_per_sec, None);
}

#[test]
fn history_keeps_the_latest_samples() {
    let reading = parse(OUTPUT).unwrap();
    let mut tracker = Tracker::default();
    let mut history = History::new(3);
    for uptime in 0..5 {
        let mut sample = tracker.next(reading.clone(), Duration::from_secs(3));
        sample.uptime_secs = uptime;
        history.push(sample);
    }
    assert_eq!(
        history.series(|s| Some(s.uptime_secs as f64)),
        vec![Some(2.0), Some(3.0), Some(4.0)]
    );
    assert_eq!(history.latest().unwrap().uptime_secs, 4);
}

#[test]
fn chart_lines_end_at_the_right_edge_and_break_on_gaps() {
    let lines = chart::polylines(&[None, Some(0.0), Some(50.0), None, Some(100.0)], 10, 100.0);
    assert_eq!(lines, vec!["6,100.0 7,50.0", "9,0.0 9,0.0"]);
    // Values above the scale are clipped to the top.
    assert_eq!(
        chart::polylines(&[Some(500.0), Some(500.0)], 2, 100.0),
        vec!["0,0.0 1,0.0"]
    );
    assert!(chart::polylines(&[None, None], 5, 100.0).is_empty());
    assert_eq!(
        chart::auto_max(&[&[Some(10.0)], &[Some(4000.0), None]], 1024.0),
        4000.0
    );
    assert_eq!(chart::auto_max(&[&[Some(10.0)]], 1024.0), 1024.0);
}

#[test]
fn numbers_are_readable() {
    assert_eq!(format::bytes(Language::Russian, 512.0), "512 Б");
    assert_eq!(format::bytes(Language::Russian, 1536.0), "1.5 КБ");
    assert_eq!(format::kilobytes(Language::Russian, 8_000_000), "7.6 ГБ");
    assert_eq!(format::kilobytes(Language::Russian, 50_000_000), "48 ГБ");
    assert_eq!(format::rate(Language::Russian, Some(2048.0)), "2.0 КБ/с");
    assert_eq!(format::rate(Language::Russian, None), "—");
    assert_eq!(format::percent(Some(42.4)), "42%");
    assert_eq!(format::uptime(Language::Russian, 93_784), "1 д 2 ч");
    assert_eq!(format::uptime(Language::Russian, 3_900), "1 ч 5 мин");
    assert_eq!(format::uptime(Language::Russian, 59), "0 мин");
    assert_eq!(format::rate(Language::English, Some(2048.0)), "2.0 KB/s");
    assert_eq!(format::uptime(Language::English, 93_784), "1 d 2 h");
    assert_eq!(Level::of(79.9), Level::Normal);
    assert_eq!(Level::of(80.0), Level::Warning);
    assert_eq!(Level::of(95.0), Level::Critical);
}

#[test]
fn updates_drive_the_server_status() {
    let mut metrics = ServerMetrics::default();
    assert_eq!(metrics.status, Status::Connecting);
    metrics.apply(Update::Online {
        system: "Linux 6.1.0 x86_64".into(),
    });
    assert_eq!(metrics.status, Status::Live);
    let sample = Tracker::default().next(parse(OUTPUT).unwrap(), Duration::ZERO);
    metrics.apply(Update::Sample(sample));
    metrics.apply(Update::Failed("сеть".into()));
    // The last known numbers stay visible while reconnecting.
    assert_eq!(metrics.status, Status::Failed("сеть".into()));
    assert!(metrics.latest().is_some());
    // The retry does not hide the failure; only success does.
    metrics.apply(Update::Connecting);
    assert_eq!(metrics.status, Status::Failed("сеть".into()));
    metrics.apply(Update::Docker(Vec::new()));
    assert_eq!(metrics.docker, Some(Vec::new()));
    metrics.apply(Update::HostKey(SshError::HostUnknown {
        fingerprint: "SHA256:a".into(),
    }));
    assert_eq!(metrics.status, Status::HostUnknown);
    metrics.apply(Update::HostKey(SshError::HostChanged {
        expected: "a".into(),
        actual: "b".into(),
    }));
    assert_eq!(metrics.status, Status::HostChanged);
}
