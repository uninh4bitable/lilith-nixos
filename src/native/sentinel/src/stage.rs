// One process throughout both measurements. Render detailed tables only after
// the last sample so decoding a trace cannot inflate the next measurement.
use crate::{
    Result, capture,
    linux::{Graphics, Inventory},
    pulse, report,
};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    path::Path,
    time::{Duration, Instant},
};

fn blockers(i: &Inventory) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for p in i.processes.values() {
        if matches!(p.group, "development" | "external" | "driver") {
            names.insert(p.name.clone());
        }
    }
    for g in ["birthday", "lilith"] {
        if i.processes.values().filter(|p| p.group == g).count() != 1 {
            names.insert(format!("expected one {g}"));
        }
    }
    names
}

fn settled(since: &mut Option<Instant>, now: Instant, clear: bool) -> bool {
    if !clear {
        *since = None;
        return false;
    }
    now.duration_since(*since.get_or_insert(now)) >= Duration::from_secs(60)
}
fn wait() -> Result<()> {
    let start = Instant::now();
    let mut since = None;
    let mut last = None;
    while start.elapsed() < Duration::from_secs(900) {
        let inventory = Inventory::scan(Path::new("/proc"), &Graphics::default(), None)?;
        let names = blockers(&inventory);
        if last.as_ref() != Some(&names) {
            eprintln!("+{}s blockers: {:?}", start.elapsed().as_secs(), names);
        }
        if settled(&mut since, Instant::now(), names.is_empty()) {
            return Ok(());
        }
        last = Some(names);
        std::thread::sleep(Duration::from_secs(5));
    }
    Err("no continuous 60 s clean interval in 15 minutes".into())
}

pub fn run(dir: &str) -> Result<()> {
    wait()?;
    let dir = Path::new(dir);
    for (file, scenario, repeat, seconds) in [
        ("idle", "warm-idle", "3", "60"),
        ("stability", "soak", "1", "1200"),
    ] {
        let path = dir.join(format!("{file}.json"));
        let options = [
            "--profile",
            "clean-idle",
            "--scenario",
            scenario,
            "--revision",
            "installed",
            "--conditions",
            "laptop-static-ac-awake-v1",
            "--repeat",
            repeat,
            "--seconds",
            seconds,
            "--interval-ms",
            "5000",
        ]
        .map(String::from);
        eprintln!("Starting {scenario}");
        capture::capture(true, path.to_str().ok_or("invalid path")?, &options)?;
    }
    for (file, md) in [("idle", "report.md"), ("stability", "stability.md")] {
        let path = dir.join(format!("{file}.json"));
        let output = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(dir.join(md))?;
        let status = std::process::Command::new(std::env::current_exe()?)
            .arg("detail")
            .arg(&path)
            .stdout(output)
            .status()?;
        if !status.success() {
            return Err("report failed".into());
        }
    }
    eprintln!("Finished both reports");
    pulse_phase(dir)
}

/// After the reference, what the shell starts and how often its threads wake over
/// five minutes, and the thread and descriptor kinds of shell and compositor, so a later
/// count difference can be attributed. Separate files; the reference above is unchanged.
fn pulse_phase(dir: &Path) -> Result<()> {
    let inventory = Inventory::scan(Path::new("/proc"), &Graphics::default(), None)?;
    let pid = |group: &str| {
        inventory
            .processes
            .iter()
            .find(|(_, p)| p.group == group)
            .map(|(pid, _)| *pid)
            .ok_or(format!("no {group} process"))
    };
    let (shell, lilith) = (pid("birthday")?, pid("lilith")?);
    for (file, target, seconds, interval) in [
        ("pulse-lilith.json", lilith, 1.0, 50),
        ("pulse-shell.json", shell, 300.0, 5),
    ] {
        eprintln!("Starting pulse {file}");
        let json = pulse::measure(target, seconds, interval)?;
        fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(dir.join(file))?
            .write_all(json.as_bytes())?;
    }
    eprintln!("Finished pulse");
    Ok(())
}

#[derive(Deserialize)]
struct Trace {
    samples: Vec<Sample>,
}
#[derive(Deserialize)]
struct Sample {
    repetition: u64,
    at_s: f64,
    system: Memory,
    inventory: Tree,
}
#[derive(Deserialize)]
struct Memory {
    memory_kib: BTreeMap<String, u64>,
}
#[derive(Deserialize)]
struct Tree {
    processes: BTreeMap<u32, Row>,
}
#[derive(Deserialize)]
struct Row {
    name: String,
    group: String,
    start: u64,
    memory_kib: BTreeMap<String, u64>,
    threads: u64,
    fds: Option<usize>,
}
fn mib(v: Option<u64>) -> String {
    v.map_or_else(|| "—".into(), |n| format!("{:.3}", n as f64 / 1024.))
}
pub fn detail(path: &str) -> Result<()> {
    let r = capture::Report::load(path)?;
    report::show(&r, true);
    let trace: Trace = serde_json::from_reader(std::io::BufReader::new(fs::File::open(path)?))?;
    println!(
        "\n## Memory evolution (MiB)\n\nRun | Second | Global | Birthday PSS | Birthday USS | Lilith PSS | XWayland PSS\n---|---:|---:|---:|---:|---:|---:"
    );
    let mut rows = BTreeMap::new();
    for s in &trace.samples {
        let m = &s.system.memory_kib;
        let sum = |g: &str, k: &str| {
            let mut ps = s
                .inventory
                .processes
                .values()
                .filter(|p| p.group == g)
                .peekable();
            ps.peek()?;
            ps.map(|p| p.memory_kib.get(k).copied())
                .sum::<Option<u64>>()
        };
        println!(
            "{} | {:.1} | {} | {} | {} | {} | {}",
            s.repetition + 1,
            s.at_s,
            mib(crate::linux::difference(m, "MemTotal", "MemAvailable")),
            mib(sum("birthday", "Pss")),
            mib(sum("birthday", "Uss")),
            mib(sum("lilith", "Pss")),
            mib(sum("xwayland", "Pss"))
        );
        for (pid, p) in &s.inventory.processes {
            let key = (pid, p.start, &p.name, &p.group);
            let entry = rows.entry(key).or_insert((p, p, 0));
            entry.1 = p;
            entry.2 += 1;
        }
    }
    println!(
        "\n## Processes · first and last observations (MiB)\n\nPID | Start ticks | Name | Group | Samples | First PSS | Last PSS | Last USS | Last RSS | Threads | FDs\n---|---|---|---|---:|---:|---:|---:|---:|---:|---:"
    );
    for ((pid, start, name, g), (a, b, n)) in rows {
        let name = name.escape_default().to_string().replace('|', "/");
        println!(
            "{pid} | {start} | `{name}` | {g} | {n} | {} | {} | {} | {} | {} | {}",
            mib(a.memory_kib.get("Pss").copied()),
            mib(b.memory_kib.get("Pss").copied()),
            mib(b.memory_kib.get("Uss").copied()),
            mib(b.memory_kib.get("Rss").copied()),
            b.threads,
            b.fds.map_or_else(|| "—".into(), |v| v.to_string())
        );
    }
    std::io::stdout().flush()?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn interruption_restarts_settling() {
        let t = Instant::now();
        let mut since = None;
        for (secs, clear, ready) in [
            (0, true, false),
            (59, false, false),
            (60, true, false),
            (119, true, false),
            (120, true, true),
        ] {
            assert_eq!(
                settled(&mut since, t + Duration::from_secs(secs), clear),
                ready
            );
        }
    }
}
