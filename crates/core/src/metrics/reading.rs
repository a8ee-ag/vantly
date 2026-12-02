//! One read-only shell command that dumps `/proc` counters and `df`, and the
//! parser for its output. Nothing is installed on the server.

use thiserror::Error;

/// POSIX sh, no bash; every section is introduced by an `@@name` line.
///
/// `@@phys` lists interfaces backed by a device (`/sys/class/net/*/device`):
/// bonds, VLANs, bridges and tunnels have none, and their traffic is already
/// counted on the device below them.
///
/// `df -l` skips network mounts (NFS, CIFS, sshfs): a dead NFS server would
/// hang `df` in an unkillable state on every reading. `df -T` adds the
/// filesystem type, so ZFS and btrfs count and tmpfs/overlay do not, whatever
/// the device name. `timeout` caps it on the server. All three are probed
/// first, not chained with `||`: `df` exits 1 after printing when one mount
/// fails, and a fallback would print every disk twice. busybox `df` may lack
/// `-l` and `-T`; a server without `timeout` still gets plain `df`.
pub const COMMAND: &str = "export LC_ALL=C; \
echo @@stat; head -n 1 /proc/stat; \
echo @@cpus; grep -c '^cpu[0-9]' /proc/stat; \
echo @@mem; cat /proc/meminfo; \
echo @@load; cat /proc/loadavg; \
echo @@uptime; cat /proc/uptime; \
echo @@net; cat /proc/net/dev; \
echo @@phys; for i in /sys/class/net/*; do [ -e \"$i/device\" ] && echo \"${i##*/}\"; done; \
echo @@df; l=; t=; T=; df -l / >/dev/null 2>&1 && l=-l; \
df -T / >/dev/null 2>&1 && T=-T; \
command -v timeout >/dev/null 2>&1 && t='timeout 5'; \
$t df -P -k $T $l 2>/dev/null; \
true";

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ReadingError {
    #[error("not a Linux server")]
    NotLinux,
    #[error("unexpected server output ({0})")]
    Malformed(&'static str),
}

impl From<&ReadingError> for vantly_i18n::Message {
    fn from(error: &ReadingError) -> Self {
        use vantly_i18n::{Message, Text};
        match error {
            ReadingError::NotLinux => Text::MetricsNotLinux.into(),
            ReadingError::Malformed(part) => {
                Message::from(Text::MetricsMalformed).with("part", *part)
            }
        }
    }
}
vantly_i18n::owned_message!(ReadingError);

/// Cumulative CPU jiffies; only differences between two readings mean anything.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CpuTimes {
    pub busy: u64,
    pub idle: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Memory {
    pub total_kb: u64,
    pub available_kb: u64,
    pub swap_total_kb: u64,
    pub swap_free_kb: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Disk {
    pub device: String,
    pub mount: String,
    pub used_kb: u64,
    pub available_kb: u64,
}

impl Disk {
    /// Saturating: the numbers come from the server and may be absurd.
    pub fn total_kb(&self) -> u64 {
        self.used_kb.saturating_add(self.available_kb)
    }

    /// Same formula as `df`: reserved blocks are not counted as free.
    pub fn percent(&self) -> f32 {
        percent(self.used_kb, self.total_kb())
    }
}

/// Raw counters at one moment.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reading {
    pub cpu: CpuTimes,
    pub cpus: u32,
    pub memory: Memory,
    pub load: [f32; 3],
    pub uptime_secs: u64,
    /// Physical interfaces only (loopback, bridges, bonds, VLANs excluded),
    /// each once. Kept apart so a new interface does not look like traffic.
    pub interfaces: Vec<Traffic>,
    pub disks: Vec<Disk>,
}

/// Cumulative byte counters of one interface.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Traffic {
    pub name: String,
    pub rx_bytes: u64,
    pub tx_bytes: u64,
}

impl Reading {
    pub fn rx_bytes(&self) -> u64 {
        self.interfaces
            .iter()
            .fold(0, |sum, i| sum.saturating_add(i.rx_bytes))
    }

    pub fn tx_bytes(&self) -> u64 {
        self.interfaces
            .iter()
            .fold(0, |sum, i| sum.saturating_add(i.tx_bytes))
    }
}

pub fn percent(part: u64, whole: u64) -> f32 {
    if whole == 0 {
        0.0
    } else {
        (part as f64 * 100.0 / whole as f64) as f32
    }
}

fn section<'a>(output: &'a str, name: &str) -> Option<&'a str> {
    let marker = format!("@@{name}\n");
    let start = output.find(&marker)? + marker.len();
    let rest = &output[start..];
    // An empty section is followed directly by the next marker; without this
    // it would swallow the next section (an empty `@@phys` would list `df`).
    if rest.starts_with("@@") {
        return Some("");
    }
    let end = rest.find("\n@@").map(|i| i + 1).unwrap_or(rest.len());
    Some(&rest[..end])
}

fn parse_cpu(text: &str) -> Option<CpuTimes> {
    let mut fields = text.lines().next()?.split_whitespace();
    if fields.next()? != "cpu" {
        return None;
    }
    // user nice system idle iowait irq softirq steal; guest time is already in user.
    let values: Vec<u64> = fields
        .take(8)
        .map(|v| v.parse().ok())
        .collect::<Option<_>>()?;
    if values.len() < 4 {
        return None;
    }
    // Saturating: a hostile server could send numbers that overflow, and a
    // panic here would stop the monitor.
    let idle = values[3].saturating_add(values.get(4).copied().unwrap_or(0));
    let total = values.iter().fold(0u64, |sum, v| sum.saturating_add(*v));
    Some(CpuTimes {
        busy: total.saturating_sub(idle),
        idle,
    })
}

fn parse_memory(text: &str) -> Option<Memory> {
    let mut memory = Memory::default();
    let mut free = None;
    let mut available = None;
    let mut buffers = 0;
    let mut cached = 0;
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let (Some(name), Some(value)) = (parts.next(), parts.next()) else {
            continue;
        };
        let Ok(value) = value.parse::<u64>() else {
            continue;
        };
        match name {
            "MemTotal:" => memory.total_kb = value,
            "MemAvailable:" => available = Some(value),
            "MemFree:" => free = Some(value),
            "Buffers:" => buffers = value,
            "Cached:" => cached = value,
            "SwapTotal:" => memory.swap_total_kb = value,
            "SwapFree:" => memory.swap_free_kb = value,
            _ => {}
        }
    }
    if memory.total_kb == 0 {
        return None;
    }
    // Kernels before 3.14 have no MemAvailable. A real 0 (the edge of OOM)
    // is kept: estimating from free + cache would show the server healthier
    // than it is exactly when it matters.
    memory.available_kb = match available {
        Some(value) => value,
        None => free?
            .saturating_add(buffers)
            .saturating_add(cached)
            .min(memory.total_kb),
    };
    Some(memory)
}

/// `NaN` or `inf` is not a load; the reading is rejected like any garbage.
fn parse_load(text: &str) -> Option<[f32; 3]> {
    let mut fields = text
        .split_whitespace()
        .map(|v| v.parse::<f32>().ok().filter(|v| v.is_finite() && *v >= 0.0));
    Some([fields.next()??, fields.next()??, fields.next()??])
}

/// Used only when the server does not list its device-backed interfaces
/// (no `/sys`, or a container whose interfaces are all virtual). Traffic of
/// these links is already counted on the interface below them.
fn virtual_interface(name: &str) -> bool {
    name == "lo"
        // VLANs: eth0.100, bond0.20
        || name.contains('.')
        || [
            "veth", "docker", "br", "vmbr", "virbr", "lxcbr", "lxdbr", "cni", "flannel", "cali",
            "tun", "tap", "wg", "bond", "team", "vlan", "vxlan", "genev", "gre", "erspan", "ip6",
            "sit", "ipip", "ifb", "dummy", "vnet", "macvtap", "kube-", "nodelocaldns", "lxc", "zt",
            "tailscale",
        ]
        .iter()
        .any(|prefix| name.starts_with(prefix))
}

/// `physical` comes from `@@phys`; when it is empty the name filter decides.
fn parse_net(text: &str, physical: &[&str]) -> Vec<Traffic> {
    let mut interfaces: Vec<Traffic> = Vec::new();
    for line in text.lines() {
        let Some((name, counters)) = line.split_once(':') else {
            continue;
        };
        let name = name.trim();
        if name.contains('|') || name == "lo" {
            continue;
        }
        let counted = if physical.is_empty() {
            !virtual_interface(name)
        } else {
            physical.contains(&name)
        };
        if !counted || interfaces.iter().any(|i| i.name == name) {
            continue;
        }
        let values: Vec<u64> = counters
            .split_whitespace()
            .filter_map(|v| v.parse().ok())
            .collect();
        if values.len() >= 9 {
            interfaces.push(Traffic {
                name: name.to_owned(),
                rx_bytes: values[0],
                tx_bytes: values[8],
            });
        }
    }
    interfaces
}

/// Filesystems that hold data on a local disk. Everything else (tmpfs,
/// overlay, squashfs of snaps, devtmpfs, …) is not a disk worth watching.
const DISK_TYPES: &[&str] = &[
    "ext2", "ext3", "ext4", "xfs", "btrfs", "zfs", "f2fs", "jfs", "reiserfs", "bcachefs", "vfat",
    "exfat", "ntfs", "ntfs3", "fuseblk",
];

/// One `df` row worth showing: device, type (when `-T` worked), sizes, mount.
fn df_row<'a>(fields: &[&'a str], typed: bool) -> Option<(&'a str, Option<&'a str>, Disk)> {
    let (kind, rest) = if typed {
        (Some(*fields.get(1)?), fields.get(2..)?)
    } else {
        (None, fields.get(1..)?)
    };
    if rest.len() < 5 {
        return None;
    }
    let device = fields[0];
    let wanted = match kind {
        Some(kind) => DISK_TYPES.contains(&kind),
        // Without types only real block devices are known to be disks.
        None => device.starts_with("/dev/"),
    };
    if !wanted || device.starts_with("/dev/loop") {
        return None;
    }
    let disk = Disk {
        device: device.to_owned(),
        mount: rest[4..].join(" "),
        used_kb: rest[1].parse().ok()?,
        available_kb: rest[2].parse().ok()?,
    };
    Some((device, kind, disk))
}

/// Real disks only; the same device mounted twice is listed once. ZFS
/// datasets of one pool share its free space, so they become one row per
/// pool: used summed, free space as the pool reports it.
fn parse_df(text: &str) -> Vec<Disk> {
    let mut lines = text.lines();
    let typed = lines
        .next()
        .is_some_and(|header| header.split_whitespace().nth(1) == Some("Type"));
    let mut disks: Vec<Disk> = Vec::new();
    for line in lines {
        let fields: Vec<&str> = line.split_whitespace().collect();
        let Some((device, kind, mut disk)) = df_row(&fields, typed) else {
            continue;
        };
        if kind == Some("zfs") {
            let pool = device.split('/').next().unwrap_or(device);
            if let Some(known) = disks.iter_mut().find(|d| d.device == pool) {
                known.used_kb = known.used_kb.saturating_add(disk.used_kb);
                known.available_kb = known.available_kb.max(disk.available_kb);
                continue;
            }
            disk.device = pool.to_owned();
        } else if disks.iter().any(|d| d.device == device) {
            continue;
        }
        disks.push(disk);
    }
    disks
}

pub fn parse(output: &str) -> Result<Reading, ReadingError> {
    let stat = section(output, "stat").ok_or(ReadingError::Malformed("no sections"))?;
    if stat.trim().is_empty() {
        return Err(ReadingError::NotLinux);
    }
    let cpu = parse_cpu(stat).ok_or(ReadingError::NotLinux)?;
    let cpus = section(output, "cpus")
        .and_then(|t| t.trim().parse().ok())
        .filter(|n| *n > 0)
        .unwrap_or(1);
    let memory = section(output, "mem")
        .and_then(parse_memory)
        .ok_or(ReadingError::Malformed("memory"))?;
    let load = section(output, "load")
        .and_then(parse_load)
        .ok_or(ReadingError::Malformed("load"))?;
    let uptime_secs = section(output, "uptime")
        .and_then(|t| t.split_whitespace().next()?.parse::<f64>().ok())
        .filter(|secs| secs.is_finite() && *secs >= 0.0)
        .map(|secs| secs as u64)
        .unwrap_or(0);
    let physical: Vec<&str> = section(output, "phys")
        .map(|t| t.lines().map(str::trim).filter(|l| !l.is_empty()).collect())
        .unwrap_or_default();
    let interfaces = section(output, "net")
        .map(|t| parse_net(t, &physical))
        .unwrap_or_default();
    let disks = section(output, "df").map(parse_df).unwrap_or_default();
    Ok(Reading {
        cpu,
        cpus,
        memory,
        load,
        uptime_secs,
        interfaces,
        disks,
    })
}
