//! Activity of one process over a window: descendants it starts, context switches per
//! thread and CPU. Polling /proc cannot see a child that lives less than one interval, so
//! counts are a lower bound. Only thread and child `comm` names leave the machine's /proc:
//! no arguments, paths or environment.
use serde::Serialize;
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    thread::sleep,
    time::{Duration, Instant},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn read(path: &str) -> Option<String> {
    fs::read_to_string(path).ok()
}
/// Fields from `state` on (index = proc(5) field number - 3), after the parenthesised comm,
/// which can itself contain spaces. `state` is not numeric and reads as 0.
fn stat_tail(pid: u32) -> Option<Vec<u64>> {
    let s = read(&format!("/proc/{pid}/stat"))?;
    let rest = &s[s.rfind(')')? + 2..];
    Some(
        rest.split_whitespace()
            .map(|v| v.parse().unwrap_or(0))
            .collect(),
    )
}
fn comm(path: &str) -> String {
    read(path).map(|s| s.trim().to_string()).unwrap_or_default()
}
fn switches(pid: u32, tid: &str) -> Option<(u64, u64)> {
    let s = read(&format!("/proc/{pid}/task/{tid}/status"))?;
    let field = |k: &str| {
        s.lines()
            .find_map(|l| l.strip_prefix(k))
            .and_then(|v| v.trim().parse::<u64>().ok())
    };
    Some((
        field("voluntary_ctxt_switches:")?,
        field("nonvoluntary_ctxt_switches:")?,
    ))
}
fn children(pid: u32) -> Vec<u32> {
    let Ok(tasks) = fs::read_dir(format!("/proc/{pid}/task")) else {
        return vec![];
    };
    tasks
        .flatten()
        .filter_map(|t| {
            read(&format!(
                "/proc/{pid}/task/{}/children",
                t.file_name().to_str()?
            ))
        })
        .flat_map(|s| {
            s.split_whitespace()
                .filter_map(|v| v.parse().ok())
                .collect::<Vec<u32>>()
        })
        .collect()
}
fn descendants(root: u32) -> Vec<u32> {
    let (mut out, mut stack) = (vec![], vec![root]);
    while let Some(p) = stack.pop() {
        for c in children(p) {
            out.push(c);
            stack.push(c);
        }
    }
    out
}
/// Start time in ticks distinguishes a reused PID.
fn start_ticks(pid: u32) -> Option<u64> {
    stat_tail(pid)?.get(19).copied()
}
fn threads(pid: u32) -> BTreeMap<String, (String, u64, u64)> {
    let mut out = BTreeMap::new();
    if let Ok(tasks) = fs::read_dir(format!("/proc/{pid}/task")) {
        for t in tasks.flatten() {
            let tid = t.file_name().to_string_lossy().to_string();
            if let Some((v, n)) = switches(pid, &tid) {
                out.insert(
                    tid.clone(),
                    (comm(&format!("/proc/{pid}/task/{tid}/comm")), v, n),
                );
            }
        }
    }
    out
}
/// Descriptor kinds without paths: `anon_inode:[eventfd]`, `socket`, `pipe`, `/dev/dri`, `file`.
fn fd_kinds(pid: u32) -> BTreeMap<String, u64> {
    let mut out = BTreeMap::new();
    if let Ok(fds) = fs::read_dir(format!("/proc/{pid}/fd")) {
        for fd in fds.flatten() {
            let Ok(target) = fs::read_link(fd.path()) else {
                continue;
            };
            let t = target.to_string_lossy();
            let kind = if let Some(a) = t.strip_prefix("anon_inode:") {
                format!("anon:{}", a.trim_matches(['[', ']']))
            } else if let Some((k, _)) = t.split_once(":[") {
                k.to_string()
            } else if t.starts_with("/dev/dri/") {
                "drm".into()
            } else if t.starts_with("/dmabuf") {
                "dmabuf".into()
            } else if t.starts_with("/memfd:") || t.starts_with("/dev/shm/") {
                "shm".into()
            } else if t.starts_with("/dev/") {
                "device".into()
            } else {
                "file".into()
            };
            *out.entry(kind).or_default() += 1;
        }
    }
    out
}

#[derive(Serialize)]
struct ThreadRow {
    name: String,
    tids: usize,
    switches: u64,
    voluntary: u64,
    per_min: f64,
}
#[derive(Serialize)]
struct Spawn {
    comm: String,
    count: u64,
    per_min: f64,
}
#[derive(Serialize)]
struct Pulse {
    schema: &'static str,
    note: &'static str,
    pid: u32,
    comm: String,
    seconds: f64,
    interval_ms: u64,
    polls: u64,
    late_polls: u64,
    cpu_pct: f64,
    cpu_ticks: u64,
    reaped_child_ticks: u64,
    threads_start: usize,
    threads_end: usize,
    fds_start: BTreeMap<String, u64>,
    fds_end: BTreeMap<String, u64>,
    switches_per_min: f64,
    thread_switches: Vec<ThreadRow>,
    spawns_total: u64,
    spawns_per_min: f64,
    spawns: Vec<Spawn>,
    resident_children_start: Vec<String>,
    resident_children_end: Vec<String>,
}

pub fn run(args: &[String]) -> Result<()> {
    let pid: u32 = args.first().ok_or("pulse PID")?.parse()?;
    let (mut seconds, mut interval_ms) = (60.0_f64, 2_u64);
    let mut it = args[1..].iter();
    while let Some(flag) = it.next() {
        let value = it.next().ok_or("missing value")?;
        match flag.as_str() {
            "--seconds" => seconds = value.parse()?,
            "--interval-ms" => interval_ms = value.parse()?,
            _ => return Err(format!("unknown option {flag}").into()),
        }
    }
    println!("{}", measure(pid, seconds, interval_ms)?);
    Ok(())
}

/// One window as pretty JSON (schema `pulse-1`).
pub fn measure(pid: u32, seconds: f64, interval_ms: u64) -> Result<String> {
    if !(1.0..=86_400.0).contains(&seconds) || !(1..=1000).contains(&interval_ms) {
        return Err("seconds 1..86400, interval-ms 1..1000".into());
    }
    let start_identity = start_ticks(pid).ok_or("no such process")?;
    // SAFETY: sysconf takes no pointers.
    let hz = unsafe { libc::sysconf(libc::_SC_CLK_TCK) }.max(1) as f64;
    let cpu = |pid| stat_tail(pid).map(|v| (v[11] + v[12], v[13] + v[14]));
    let names = |set: &[u32]| {
        let mut v: Vec<String> = set
            .iter()
            .map(|p| comm(&format!("/proc/{p}/comm")))
            .collect();
        v.sort();
        v
    };

    let resident = descendants(pid);
    let resident_names = names(&resident);
    let resident_ids: Vec<(u32, Option<u64>)> =
        resident.iter().map(|&p| (p, start_ticks(p))).collect();
    let t0 = threads(pid);
    let fds_start = fd_kinds(pid);
    let (c0, r0) = cpu(pid).ok_or("unreadable stat")?;
    let began = Instant::now();
    let step = Duration::from_millis(interval_ms);
    // Last comm seen for each child, keyed by (pid, start): a child read before its exec
    // still carries the parent's name, so the name is refreshed while it lives.
    let mut seen: HashMap<(u32, u64), String> = HashMap::new();
    let (mut polls, mut late) = (0_u64, 0_u64);
    let mut next = began;
    while began.elapsed().as_secs_f64() < seconds {
        if start_ticks(pid) != Some(start_identity) {
            return Err("target process exited or was replaced".into());
        }
        for child in descendants(pid) {
            let Some(st) = start_ticks(child) else {
                continue;
            };
            if resident_ids.contains(&(child, Some(st))) {
                continue;
            }
            let name = comm(&format!("/proc/{child}/comm"));
            if !name.is_empty() {
                seen.insert((child, st), name);
            }
        }
        polls += 1;
        next += step;
        let now = Instant::now();
        if next > now {
            sleep(next - now);
        } else {
            late += 1;
            next = now;
        }
    }
    let elapsed = began.elapsed().as_secs_f64();
    let (c1, r1) = cpu(pid).ok_or("unreadable stat")?;
    let t1 = threads(pid);
    let per_min = |n: u64| n as f64 * 60.0 / elapsed;

    let mut rows: BTreeMap<String, ThreadRow> = BTreeMap::new();
    for (tid, (name, v1, n1)) in &t1 {
        let (v0, n0) = t0.get(tid).map(|(_, v, n)| (*v, *n)).unwrap_or((0, 0));
        let row = rows.entry(name.clone()).or_insert(ThreadRow {
            name: name.clone(),
            tids: 0,
            switches: 0,
            voluntary: 0,
            per_min: 0.0,
        });
        row.tids += 1;
        row.switches += (v1 + n1).saturating_sub(v0 + n0);
        row.voluntary += v1.saturating_sub(v0);
    }
    let mut thread_switches: Vec<ThreadRow> = rows.into_values().collect();
    for r in &mut thread_switches {
        r.per_min = per_min(r.switches);
    }
    thread_switches.sort_by(|a, b| b.switches.cmp(&a.switches).then(a.name.cmp(&b.name)));
    let total_switches: u64 = thread_switches.iter().map(|r| r.switches).sum();

    let mut by_comm: BTreeMap<String, u64> = BTreeMap::new();
    for name in seen.values() {
        *by_comm.entry(name.clone()).or_default() += 1;
    }
    let mut spawns: Vec<Spawn> = by_comm
        .into_iter()
        .map(|(comm, count)| Spawn {
            comm,
            count,
            per_min: per_min(count),
        })
        .collect();
    spawns.sort_by(|a, b| b.count.cmp(&a.count).then(a.comm.cmp(&b.comm)));
    let spawns_total = seen.len() as u64;
    let ticks = c1.saturating_sub(c0);
    let end_children = descendants(pid);
    let report = Pulse {
        schema: "pulse-1",
        note: "spawns are a lower bound: children shorter than one interval can be missed",
        pid,
        comm: comm(&format!("/proc/{pid}/comm")),
        seconds: elapsed,
        interval_ms,
        polls,
        late_polls: late,
        cpu_pct: ticks as f64 / hz / elapsed * 100.0,
        cpu_ticks: ticks,
        reaped_child_ticks: r1.saturating_sub(r0),
        threads_start: t0.len(),
        threads_end: t1.len(),
        fds_start,
        fds_end: fd_kinds(pid),
        switches_per_min: per_min(total_switches),
        thread_switches,
        spawns_total,
        spawns_per_min: per_min(spawns_total),
        spawns,
        resident_children_start: resident_names,
        resident_children_end: names(&end_children),
    };
    Ok(serde_json::to_string_pretty(&report)?)
}
