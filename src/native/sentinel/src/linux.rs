use serde::Serialize;
use std::{collections::BTreeMap, ffi::OsStr, fs, io, os::unix::ffi::OsStrExt, path::Path};

pub type Counters = BTreeMap<String, u64>;
fn read(p: impl AsRef<Path>) -> Option<String> {
    fs::read_to_string(p).ok().map(|s| s.trim().to_string())
}
fn number(s: &str) -> Option<u64> {
    s.split_whitespace().next()?.parse().ok()
}
fn fields(s: &str) -> Counters {
    s.lines()
        .filter_map(|l| {
            let (k, v) = l.split_once(':')?;
            Some((k.to_string(), number(v)?))
        })
        .collect()
}
pub fn difference(m: &Counters, a: &str, b: &str) -> Option<u64> {
    m.get(a)?.checked_sub(*m.get(b)?)
}

#[derive(Debug, Serialize, Default)]
pub struct System {
    pub memory_kib: Counters,
    pub zram_bytes: Counters,
    pub events: Counters,
    pub pressure_us: Counters,
    pub gpu: BTreeMap<String, String>,
    pub rc6_ms: Counters,
    pub power: BTreeMap<String, String>,
    /// State published by the running shell (see `caffeine`); absent from older captures.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub shell: BTreeMap<String, String>,
}
fn events(stat: &str) -> Counters {
    let mut e = Counters::new();
    for line in stat.lines() {
        let mut parts = line.split_whitespace();
        match parts.next() {
            Some("cpu") => {
                // guest and guest_nice already included in user/nice
                if let Ok(v) = parts
                    .take(8)
                    .map(str::parse::<u64>)
                    .collect::<Result<Vec<_>, _>>()
                {
                    if v.len() == 8 {
                        e.insert("total_ticks".into(), v.iter().sum());
                        e.insert("busy_ticks".into(), v.iter().sum::<u64>() - v[3] - v[4]);
                    }
                }
            }
            Some(k @ ("ctxt" | "processes" | "intr" | "softirq")) => {
                if let Some(v) = parts.next().and_then(number) {
                    e.insert(k.into(), v);
                }
            }
            _ => {}
        }
    }
    e
}
fn pressure(s: &str) -> Counters {
    s.lines()
        .filter_map(|l| {
            let (k, rest) = l.split_once(' ')?;
            Some((k.into(), number(rest.split_once("total=")?.1)?))
        })
        .collect()
}
fn devices(path: &Path) -> impl Iterator<Item = (String, std::path::PathBuf)> {
    fs::read_dir(path)
        .into_iter()
        .flatten()
        .flatten()
        .map(|d| (d.file_name().to_string_lossy().into_owned(), d.path()))
}
#[derive(Default)]
pub struct Graphics {
    // Only inspect fdinfo for known Intel device nodes. Even if NVIDIA is active,
    // never open a device, vendor utility or its fdinfo.
    intel: BTreeMap<String, String>,
}
impl Graphics {
    pub fn sample(&mut self, sys: &Path, s: &mut System) {
        self.intel.clear();
        for (node, p) in devices(&sys.join("class/drm")) {
            if !["card", "renderD"].iter().any(|prefix| {
                node.strip_prefix(prefix)
                    .is_some_and(|n| n.parse::<u32>().is_ok())
            }) {
                continue;
            }
            let d = p.join("device");
            if read(d.join("vendor")).as_deref() != Some("0x8086") {
                continue;
            }
            let Some(dev) = fs::canonicalize(&d)
                .ok()
                .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
            else {
                continue;
            };
            self.intel.insert(format!("/dev/dri/{node}"), dev.clone());
            if node.starts_with("card") {
                s.gpu.insert(
                    format!("intel/{dev}"),
                    read(d.join("power/runtime_status")).unwrap_or_default(),
                );
                for (gt, g) in devices(&p.join("gt")) {
                    if let Some(ms) = read(g.join("rc6_residency_ms")).and_then(|v| number(&v)) {
                        s.rc6_ms.insert(format!("{dev}/{gt}"), ms);
                    }
                }
            }
        }
        // PCI inventory also covers a suspended discrete GPU without a DRM node.
        for (id, d) in devices(&sys.join("bus/pci/devices")) {
            if read(d.join("vendor")).as_deref() == Some("0x10de")
                && read(d.join("class")).is_some_and(|c| c.starts_with("0x03"))
            {
                s.gpu.insert(
                    format!("nvidia/{id}"),
                    read(d.join("power/runtime_status")).unwrap_or_else(|| "unknown".into()),
                );
            }
        }
    }
}
impl System {
    pub fn sample(proc: &Path, sys: &Path, g: &mut Graphics) -> io::Result<Self> {
        let mut s = Self {
            memory_kib: fields(&fs::read_to_string(proc.join("meminfo"))?),
            events: events(&fs::read_to_string(proc.join("stat"))?),
            ..Self::default()
        };
        for kind in ["cpu", "io", "memory"] {
            if let Some(txt) = read(proc.join("pressure").join(kind)) {
                for (k, v) in pressure(&txt) {
                    s.pressure_us.insert(format!("{kind}_{k}"), v);
                }
            }
        }
        for (n, d) in devices(&sys.join("block")) {
            if n.starts_with("zram") {
                if let Some(t) = read(d.join("mm_stat")) {
                    for (k, v) in ["original", "compressed", "allocated"]
                        .into_iter()
                        .zip(t.split_whitespace())
                    {
                        if let Some(v) = number(v) {
                            s.zram_bytes.insert(format!("{n}/{k}"), v);
                        }
                    }
                }
            }
        }
        for (_, d) in devices(&sys.join("class/power_supply")) {
            let Some(n) = read(d.join("type")) else {
                continue;
            };
            if !matches!(n.as_str(), "Mains" | "Battery")
                || read(d.join("scope")).as_deref() == Some("Device")
            {
                continue;
            }
            for field in ["online", "status"] {
                if let Some(v) = read(d.join(field)) {
                    s.power.insert(format!("{n}/{field}"), v);
                }
            }
        }
        g.sample(sys, &mut s);
        Ok(s)
    }
}

#[derive(Debug, PartialEq, Eq)]
struct Stat {
    name: String,
    ppid: u32,
    start: u64,
    ticks: u64,
    reaped_ticks: u64,
    threads: u64,
    kernel: bool,
}
fn stat(t: &str) -> Option<Stat> {
    let (head, tail) = t.rsplit_once(')')?;
    let f: Vec<_> = tail.split_whitespace().collect();
    let val = |i: usize| f.get(i - 3)?.parse::<u64>().ok();
    Some(Stat {
        name: head.split_once('(')?.1.into(),
        ppid: val(4)?.try_into().ok()?,
        start: val(22)?,
        ticks: val(14)? + val(15)?,
        reaped_ticks: val(16)? + val(17)?,
        threads: val(20)?,
        kernel: val(9)? & 0x200000 != 0,
    })
}
fn rollup(s: &str) -> Counters {
    let mut m = fields(s);
    for (key, kind) in [("Uss", "Private"), ("Shared", "Shared")] {
        if let (Some(a), Some(b)) = (
            m.get(&format!("{kind}_Clean")),
            m.get(&format!("{kind}_Dirty")),
        ) {
            m.insert(key.into(), a + b);
        }
    }
    m.retain(|k, _| {
        matches!(
            k.as_str(),
            "Rss"
                | "Pss"
                | "Uss"
                | "Shared"
                | "Swap"
                | "SwapPss"
                | "Pss_Anon"
                | "Pss_File"
                | "Pss_Shmem"
        )
    });
    m
}
#[derive(Serialize, Default, Debug)]
pub struct Process {
    pub name: String,
    pub start: u64,
    pub ppid: u32,
    pub group: &'static str,
    pub ticks: u64,
    pub reaped_ticks: u64,
    pub threads: u64,
    pub fds: Option<usize>,
    pub memory_kib: Counters,
    pub rollup_error: Option<String>,
    pub rss_estimate_kib: Option<u64>,
    #[serde(skip)]
    service: bool,
}
#[derive(Serialize, Debug, Default)]
pub struct Client {
    pub owners: Vec<u32>,
    pub counters: Counters,
}
fn drm(dev: &str, s: &str) -> Option<(String, Counters)> {
    let value = |key: &str| s.lines().find_map(|l| l.strip_prefix(key)).map(str::trim);
    if !matches!(value("drm-driver:"), Some("i915" | "xe"))
        || value("drm-pdev:").is_some_and(|p| p != dev)
    {
        return None;
    }
    let mut c = Counters::new();
    let mut id = None;
    for line in s.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        if key == "drm-client-id" {
            id = number(value);
            continue;
        }
        let mut it = value.split_whitespace();
        let Some(v) = it.next().and_then(number) else {
            continue;
        };
        let Some(unit) = it.next() else { continue };
        if key.starts_with("drm-engine-") && unit == "ns" {
            c.insert(format!("{key}_ns"), v);
        }
        if [
            "drm-total-",
            "drm-resident-",
            "drm-shared-",
            "drm-active-",
            "drm-purgeable-",
        ]
        .iter()
        .any(|p| key.starts_with(p))
        {
            let scale = match unit {
                "B" => 1,
                "KiB" => 1024,
                "MiB" => 1048576,
                _ => continue,
            };
            if let Some(bytes) = v.checked_mul(scale) {
                c.insert(format!("{key}_bytes"), bytes);
            }
        }
    }
    Some((format!("{dev}/{}", id?), c))
}
/// Caffeine as the running shell publishes it (native/birthday-shell/src/host.rs writes
/// `$XDG_RUNTIME_DIR/birthday-caffeine` as "on PID" or "off PID" whenever its inhibitor changes).
/// "on" or "off" only when exactly one shell runs and the file names that shell's PID; otherwise
/// "unknown": no shell or several, a shell that predates the file, or a file left by another process.
/// Read from the shell's own environment, so the same code serves the desktop and the sandbox.
pub fn caffeine(proc: &Path, inv: &Inventory) -> &'static str {
    let mut shells = inv
        .processes
        .keys()
        .filter(|id| inv.processes[id].group == "birthday");
    let (Some(pid), None) = (shells.next(), shells.next()) else {
        return "unknown";
    };
    let Ok(env) = fs::read(proc.join(pid.to_string()).join("environ")) else {
        return "unknown";
    };
    let Some(dir) = env
        .split(|b| *b == 0)
        .find_map(|v| v.strip_prefix(b"XDG_RUNTIME_DIR="))
        .filter(|d| !d.is_empty())
    else {
        return "unknown";
    };
    let state =
        read(Path::new(OsStr::from_bytes(dir)).join("birthday-caffeine")).unwrap_or_default();
    match state.split_whitespace().collect::<Vec<_>>()[..] {
        ["on", owner] if owner == pid.to_string() => "on",
        ["off", owner] if owner == pid.to_string() => "off",
        _ => "unknown",
    }
}
#[derive(Serialize, Default)]
pub struct Inventory {
    pub processes: BTreeMap<u32, Process>,
    pub clients: BTreeMap<String, Client>,
    pub skipped: usize,
    pub kernel_threads: usize,
    pub missed_drm: usize,
}
fn classify(pid: u32, name: &str, path: &Path) -> &'static str {
    if pid == std::process::id() {
        return "observer";
    }
    match name {
        "lilith" => "lilith",
        "startup.sh" => "auxiliary",
        "bash" | "sh"
            if read(path.join("cmdline"))
                .is_some_and(|s| s.split('\0').any(|v| v.ends_with("/lilith/startup.sh"))) =>
        {
            "auxiliary"
        }
        "thunar"
            if read(path.join("cmdline"))
                .is_some_and(|s| s.split('\0').any(|v| v == "--daemon")) =>
        {
            "auxiliary"
        }
        "Xwayland" => "xwayland",
        "birthday-shell" => {
            // The key bindings ask through the same program.
            let cmd = read(path.join("cmdline")).unwrap_or_default();
            if cmd.split('\0').nth(1) == Some("call") {
                "driver"
            } else {
                "birthday"
            }
        }
        "dbus-broker" | "dbus-broker-lau" | "systemd" | "systemd-exec" | "(sd-pam)" => "services",
        "hypridle" | "hyprpolkitagent" | "wl-paste" | "cliphist" | "mpvpaper" | "awww-daemon"
        | "swayidle" | "fcitx5" | "mako" => "auxiliary",
        "birthday-sentinel" => "driver",
        n if n.starts_with("birthday-") || n.starts_with("xdg-desktop-por") => "auxiliary",
        "claude" | "opencode" | "cursor" | "code" | "rust-analyzer" | "rustc" | "cargo"
        | "clangd" => "development",
        n if n.starts_with("codex") => "development",
        "electron" | "firefox" | "chromium" | "brave" | "ghostty" | "thunar" | "discord"
        | "steam" | "mpv" | "sober" | "RobloxPlayerBet" | "RobloxPlayer" => "external",
        "plock" | "vinput" | "xgrab" => "driver",
        _ => "",
    }
}
pub fn same(a: &Process, b: &Process) -> bool {
    a.start == b.start && a.name == b.name && a.group == b.group
}
fn lineage(all: &BTreeMap<u32, Process>, mut pid: u32) -> impl Iterator<Item = (u32, &Process)> {
    let mut child = u64::MAX;
    (0..all.len()).map_while(move |_| {
        let id = pid;
        let p = all.get(&pid)?;
        if p.start > child || p.ppid == pid {
            return None;
        }
        child = p.start;
        pid = p.ppid;
        Some((id, p))
    })
}
fn scope(all: &mut BTreeMap<u32, Process>, root: Option<(u32, u64)>) {
    // With the test harness as root, keep helpers outside the compositor
    // tree (including the fullscreen Wayland probe) separately attributable.
    if let Some((pid, start)) = root {
        if let Some(p) = all
            .get_mut(&pid)
            .filter(|p| p.start == start && p.group.is_empty())
        {
            p.group = "driver";
        }
    }
    let groups: Vec<_> = all
        .iter()
        .filter_map(|(&pid, p)| {
            if let Some(r) = root {
                if p.group != "observer" && !lineage(all, pid).any(|(i, a)| (i, a.start) == r) {
                    return None;
                }
            }
            let group = if !p.group.is_empty() {
                p.group
            } else {
                match lineage(all, pid)
                    .skip(1)
                    .map(|(_, a)| a.group)
                    .find(|g| !g.is_empty())
                {
                    Some("birthday" | "auxiliary") => "auxiliary",
                    Some("development") => "development",
                    Some("driver") => "driver",
                    Some("external" | "lilith") => "external",
                    _ if p.service => "services",
                    _ => "external",
                }
            };
            Some((pid, group))
        })
        .collect();
    let groups: BTreeMap<_, _> = groups.into_iter().collect();
    all.retain(|id, p| {
        if let Some(&group) = groups.get(id) {
            p.group = group;
            true
        } else {
            false
        }
    });
}
impl Inventory {
    pub fn scan(proc: &Path, g: &Graphics, root: Option<(u32, u64)>) -> io::Result<Self> {
        let mut inv = Self::default();
        for entry in fs::read_dir(proc)? {
            let Ok(entry) = entry else {
                inv.skipped += 1;
                continue;
            };
            let Ok(pid) = entry.file_name().to_string_lossy().parse::<u32>() else {
                continue;
            };
            let path = entry.path();
            let get = || read(path.join("stat")).and_then(|s| stat(&s));
            let Some(a) = get() else {
                inv.skipped += 1;
                continue;
            };
            if a.kernel {
                inv.kernel_threads += 1;
                continue;
            }
            let group = classify(pid, &a.name, &path);
            let service = read(path.join("cgroup")).is_some_and(|c| {
                c.contains("/system.slice/")
                    || c.ends_with(".service")
                    || c.ends_with("/init.scope")
            }) || fs::metadata(&path).is_ok_and(|m| {
                std::os::unix::fs::MetadataExt::uid(&m) != unsafe { libc::geteuid() }
            });
            let mut p = Process {
                name: a.name,
                start: a.start,
                ppid: a.ppid,
                ticks: a.ticks,
                reaped_ticks: a.reaped_ticks,
                threads: a.threads,
                group,
                service,
                ..Default::default()
            };
            process_memory(&mut p, &path, fs::read_to_string(path.join("smaps_rollup")));
            let mut clients = BTreeMap::new();
            if let Ok(entries) = fs::read_dir(path.join("fd")) {
                let mut n = 0;
                for entry in entries {
                    let Ok(fd) = entry else { continue };
                    n += 1;
                    let Ok(link) = fs::read_link(fd.path()) else {
                        continue;
                    };
                    let Some(dev) = g.intel.get(link.to_string_lossy().as_ref()) else {
                        continue;
                    };
                    if let Some((key, c)) =
                        read(path.join("fdinfo").join(fd.file_name())).and_then(|s| drm(dev, &s))
                    {
                        clients.insert(key, c);
                    } else {
                        inv.missed_drm += 1
                    }
                }
                p.fds = Some(n);
            }
            if !get().is_some_and(|b| b.start == p.start && b.name == p.name && b.ppid == p.ppid) {
                inv.skipped += 1;
                continue;
            }
            for (key, counters) in clients {
                let client = inv.clients.entry(key).or_insert_with(|| Client {
                    owners: vec![],
                    counters,
                });
                client.owners.push(pid);
            }
            inv.processes.insert(pid, p);
        }
        scope(&mut inv.processes, root);
        inv.clients.retain(|_, c| {
            c.owners.retain(|pid| inv.processes.contains_key(pid));
            !c.owners.is_empty()
        });
        Ok(inv)
    }
}

fn process_memory(p: &mut Process, path: &Path, result: io::Result<String>) {
    match result {
        Ok(s) => p.memory_kib = rollup(&s),
        Err(e) => {
            p.rollup_error = Some(format!("{:?}", e.kind()));
            p.rss_estimate_kib =
                read(path.join("status")).and_then(|s| fields(&s).get("VmRSS").copied());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metrics::{Metrics, Run, activity, gauges, global_rates};
    use std::os::unix::fs::symlink;

    #[test]
    fn proc_fields_are_not_whitespace_columns() {
        let p = stat("101 (a b ) c) R 2 0 0 0 0 0 1 2 3 4 25 10 7 3 20 0 8 0 777 123").unwrap();
        assert_eq!(
            (
                p.name.as_str(),
                p.ppid,
                p.ticks,
                p.reaped_ticks,
                p.threads,
                p.start
            ),
            ("a b ) c", 2, 35, 10, 8, 777)
        );
        assert!(stat("101 (gone) Z").is_none());
    }
    #[test]
    fn no_guest_double_count_or_io_wait_as_busy() {
        let m = events("cpu 10 20 30 40 50 60 70 80 90 100\nctxt 87\nprocesses 22");
        assert_eq!(
            (m["total_ticks"], m["busy_ticks"], m["ctxt"]),
            (360, 270, 87)
        );
        let a = System {
            pressure_us: pressure("some avg10=3.4 total=5\nfull avg10=0 total=15"),
            ..Default::default()
        };
        let b = System {
            pressure_us: pressure("some avg10=0 total=10005\nfull avg10=0 total=3"),
            ..Default::default()
        };
        let mut m = Metrics::new();
        global_rates(&mut m, &a, &b, 2.);
        assert_eq!(m["psi.some_pct"], 0.5);
        assert!(!m.contains_key("psi.full_pct"));
    }
    #[test]
    fn pss_does_not_change_global_or_mix_with_rss() {
        let mut s = System {
            memory_kib: fields("MemTotal: 4096 kB\nMemAvailable: 1023 kB\nSwapTotal: 1 kB"),
            ..Default::default()
        };
        let mut i = Inventory::default();
        for id in [1, 2] {
            let memory_kib = rollup(
                "Pss: 513 kB\nRss: 1024 kB\nPrivate_Clean: 4 kB\nPrivate_Dirty: 5 kB\nShared_Clean: 1014 kB\nShared_Dirty: 1 kB",
            );
            i.processes.insert(
                id,
                Process {
                    memory_kib,
                    group: "birthday",
                    ..Default::default()
                },
            );
        }
        let m = gauges(&s, &i);
        assert_eq!(m["birthday.pss_mib"], 1026. / 1024.);
        assert_eq!(m["birthday.uss_mib"], 18. / 1024.);
        assert_eq!(m["birthday.shared_mib"], 2030. / 1024.);
        assert_eq!(m["system.used_mib"], 3073. / 1024.);
        assert!(!m.contains_key("system.swap_mib"));
        s.memory_kib.remove("MemAvailable");
        assert!(!gauges(&s, &i).contains_key("system.used_mib"));
    }
    #[test]
    fn permission_error_keeps_partial_pss_distinct() {
        let mut p = Process {
            group: "services",
            ..Default::default()
        };
        process_memory(
            &mut p,
            Path::new("/proc/self"),
            Err(io::ErrorKind::PermissionDenied.into()),
        );
        assert_eq!(p.rollup_error.as_deref(), Some("PermissionDenied"));
        assert!(p.memory_kib.is_empty());
        let mut i = Inventory::default();
        i.processes.insert(1, p);
        i.processes.insert(
            2,
            Process {
                group: "services",
                memory_kib: rollup("Pss: 3 kB"),
                ..Default::default()
            },
        );
        let m = gauges(&System::default(), &i);
        assert_eq!(m["services.pss_mib_partial"], 3. / 1024.);
        assert!(!m.contains_key("services.pss_mib"));
    }
    #[test]
    fn caffeine_needs_the_running_shells_own_file() {
        let root = std::env::temp_dir().join(format!("sentinel-caffeine-{}", std::process::id()));
        let run = root.join("run");
        fs::create_dir_all(root.join("40")).unwrap();
        fs::create_dir_all(root.join("41")).unwrap();
        fs::create_dir_all(&run).unwrap();
        let env = format!("HOME=/h\0XDG_RUNTIME_DIR={}\0", run.display());
        fs::write(root.join("40/environ"), &env).unwrap();
        let mut i = Inventory::default();
        assert_eq!(caffeine(&root, &i), "unknown", "no shell");
        i.processes.insert(40, proc(1, 0, 0, "birthday"));
        assert_eq!(
            caffeine(&root, &i),
            "unknown",
            "no file: a shell from before Stage 03.5"
        );
        for (text, want) in [
            ("on 40\n", "on"),
            ("off 40\n", "off"),
            ("on 39\n", "unknown"),
            ("maybe 40", "unknown"),
            ("on", "unknown"),
        ] {
            fs::write(run.join("birthday-caffeine"), text).unwrap();
            assert_eq!(caffeine(&root, &i), want, "{text:?}");
        }
        fs::write(run.join("birthday-caffeine"), "on 40").unwrap();
        i.processes.insert(41, proc(1, 0, 0, "birthday"));
        assert_eq!(caffeine(&root, &i), "unknown", "two shells");
        i.processes.remove(&41);
        fs::write(root.join("40/environ"), "HOME=/h\0").unwrap();
        assert_eq!(caffeine(&root, &i), "unknown", "no runtime dir");
        fs::remove_dir_all(&root).unwrap();
    }
    fn proc(start: u64, ticks: u64, ppid: u32, group: &'static str) -> Process {
        Process {
            start,
            ticks,
            ppid,
            group,
            ..Default::default()
        }
    }
    #[test]
    fn churn_and_reparenting() {
        let mut a = Inventory::default();
        let mut b = Inventory::default();
        a.processes.insert(1, proc(1, 2, 0, "birthday"));
        a.processes.insert(2, proc(3, 3, 1, ""));
        b.processes.insert(1, proc(1, 52, 0, "birthday"));
        b.processes.insert(3, proc(4, 7, 1, ""));
        for i in [&mut a, &mut b] {
            scope(&mut i.processes, Some((1, 1)));
            assert_eq!(i.processes.len(), 2);
        }
        assert_eq!(b.processes[&3].group, "auxiliary");
        let rates = activity(&a, &b, 100., 2.);
        assert_eq!(rates["birthday.cpu_pct"], 25.);
        assert!(!rates.contains_key("auxiliary.cpu_pct"));
        b.processes.insert(1, proc(5, 77, 0, "birthday"));
        assert!(activity(&a, &b, 100., 2.).is_empty());
        let mut run = Run::default();
        run.continuity(&a, &b);
        assert!(!run.warnings.is_empty());
        scope(&mut b.processes, Some((1, 1)));
        assert!(b.processes.is_empty());
    }
    #[test]
    fn hybrid_fixture_filters_discrete_and_deduplicates_shared_client() {
        let root = std::env::temp_dir().join(format!("sentinel-fixture-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let put = |p: &str, s: &str| {
            let f = root.join(p);
            fs::create_dir_all(f.parent().unwrap()).unwrap();
            fs::write(f, s).unwrap();
        };
        put("class/drm/renderD130/device/vendor", "0x8086");
        put("class/drm/renderD128/device/vendor", "0x10de");
        put("bus/pci/devices/nv/vendor", "0x10de");
        put("bus/pci/devices/nv/class", "0x030200");
        put("bus/pci/devices/nv/power/runtime_status", "suspended");
        put("block/zram0/mm_stat", "1024 222 4096 0");
        put("meminfo", "MemTotal: 256 kB");
        put("stat", "cpu 1 2 3 4 5 6 7 8");
        let mut g = Graphics::default();
        let s = System::sample(&root, &root, &mut g).unwrap();
        assert_eq!(s.gpu["nvidia/nv"], "suspended");
        assert_eq!(s.zram_bytes["zram0/allocated"], 4096);
        assert_eq!(g.intel.len(), 1);
        for id in [90001, 90002] {
            put(
                &format!("{id}/stat"),
                "1 (lilith) S 0 0 0 0 0 0 1 2 3 4 25 10 7 3 20 0 8 0 777",
            );
            fs::create_dir(root.join(format!("{id}/fd"))).unwrap();
            for fd in 1..=3 {
                symlink(
                    if fd == 3 {
                        "/dev/dri/renderD128"
                    } else {
                        "/dev/dri/renderD130"
                    },
                    root.join(format!("{id}/fd/{fd}")),
                )
                .unwrap();
                if fd != 3 {
                    put(
                        &format!("{id}/fdinfo/{fd}"),
                        "drm-driver: i915\ndrm-client-id: 6\ndrm-engine-render: 1000 ns\ndrm-total-system0: 101 KiB",
                    );
                }
            }
        }
        let i = Inventory::scan(&root, &g, None).unwrap();
        assert_eq!(i.missed_drm, 0);
        assert_eq!(i.clients.len(), 1);
        let c = &i.clients["device/6"];
        assert_eq!(c.owners.len(), 2);
        assert_eq!(c.counters["drm-engine-render_ns"], 1000);
        assert_eq!(gauges(&s, &i)["lilith.drm-total-system0_mib"], 101. / 1024.);
        assert!(drm("gpu", "drm-driver: nvidia\ndrm-client-id: 2").is_none());
        fs::remove_dir_all(root).unwrap();
    }
}
