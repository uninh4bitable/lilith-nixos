use crate::Result;
use crate::{
    linux::{Graphics, Inventory, System, caffeine},
    metrics::{Metrics, Run, activity, gauges, global_rates, median},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs::{self, OpenOptions},
    io::{self, BufWriter, Write},
    os::unix::fs::OpenOptionsExt,
    path::Path,
    thread::sleep,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct Plan {
    pub seconds: u64,
    pub interval_ms: u64,
    pub scenario: String,
    pub profile: String,
    pub conditions: String,
    pub kernel: String,
    pub hz: u64,
    pub cores: usize,
    pub mem_total_kib: u64,
    pub swap_total_kib: Option<u64>,
}
#[derive(Serialize, Deserialize)]
pub struct Report {
    pub schema: u32,
    pub version: String,
    pub revision: String,
    pub unix_s: u64,
    pub delay_s: u64,
    pub plan: Plan,
    pub runs: Vec<Run>,
}
impl Report {
    pub fn load(path: &str) -> Result<Self> {
        let r: Self = serde_json::from_reader(io::BufReader::new(fs::File::open(path)?))?;
        if r.schema != 1 || r.runs.is_empty() {
            return Err("unsupported schema or empty capture".into());
        }
        Ok(r)
    }
}
fn cpu() -> io::Result<f64> {
    // SAFETY: the zero-initialized Linux timespec is writable for the duration of the call.
    unsafe {
        let mut t = std::mem::zeroed();
        if libc::clock_gettime(libc::CLOCK_PROCESS_CPUTIME_ID, &mut t) != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(t.tv_sec as f64 + t.tv_nsec as f64 / 1e9)
    }
}
fn peak() -> Option<f64> {
    fs::read_to_string("/proc/self/status")
        .ok()?
        .lines()
        .find_map(|l| l.strip_prefix("VmHWM:"))?
        .split_whitespace()
        .next()?
        .parse::<f64>()
        .ok()
        .map(|v| v / 1024.)
}

#[derive(Serialize)]
struct Snapshot<'a> {
    repetition: u64,
    at_s: f64,
    scan_s: f64,
    system: &'a System,
    inventory: &'a Inventory,
    activity: &'a Metrics,
}
fn measure(
    plan: &Plan,
    root: Option<(u32, u64)>,
    repetition: u64,
    out: &mut impl Write,
) -> Result<Run> {
    let mut run = Run::default();
    let mut graphics = Graphics::default();
    let mut first: Option<System> = None;
    let mut prev = None;
    let mut history: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    let mut rates = BTreeMap::new();
    let start_cpu = cpu()?;
    let mut prev_t = 0.;
    let origin = Instant::now();
    let limit = Duration::from_secs(plan.seconds);
    let interval = Duration::from_millis(plan.interval_ms);
    let mut deadline = Duration::ZERO;
    loop {
        sleep(deadline.saturating_sub(origin.elapsed()));
        let at = origin.elapsed();
        let t = at.as_secs_f64();
        let mut system = System::sample(Path::new("/proc"), Path::new("/sys"), &mut graphics)?;
        let inv = Inventory::scan(Path::new("/proc"), &graphics, root)?;
        system
            .shell
            .insert("caffeine".into(), caffeine(Path::new("/proc"), &inv).into());
        let scan = origin.elapsed() - at;
        if root.is_some_and(|(pid, _)| !inv.processes.contains_key(&pid)) {
            return Err("sandbox root exited".into());
        }
        if let Some(initial) = &first {
            if (plan.scenario.ends_with("idle") || plan.profile == "clean-idle")
                && (initial.power != system.power || initial.gpu != system.gpu)
            {
                run.warnings.insert("power state changed".into());
            }
        }
        if plan.profile == "clean-idle" && inv.processes.values().any(|p| p.group == "driver") {
            run.warnings.insert("test driver present".into());
        }
        run.observe(&system, &inv);
        let dt = t - prev_t;
        let mut act = Metrics::new();
        if let Some(old) = prev {
            run.continuity(&old, &inv);
            act = activity(&old, &inv, plan.hz as f64, dt);
            for (k, v) in &act {
                let entry = rates.entry(k.clone()).or_insert((0., 0.));
                entry.0 += v * dt;
                entry.1 += dt;
            }
        }
        for (k, v) in gauges(&system, &inv) {
            history.entry(k).or_default().push(v);
        }
        history
            .entry("observer.scan_ms".into())
            .or_default()
            .push(scan.as_secs_f64() * 1000.);
        if repetition > 0 || run.samples > 1 {
            out.write_all(b",\n")?;
        }
        serde_json::to_writer(
            &mut *out,
            &Snapshot {
                repetition,
                at_s: t,
                scan_s: scan.as_secs_f64(),
                system: &system,
                inventory: &inv,
                activity: &act,
            },
        )?;
        if at >= limit {
            run.elapsed_s = t;
            global_rates(
                &mut run.metrics,
                first.as_ref().ok_or("missing initial sample")?,
                &system,
                t,
            );
            break;
        }
        if first.is_none() {
            first = Some(system);
        }
        prev = Some(inv);
        prev_t = t;
        deadline += interval;
        while deadline < limit && deadline <= origin.elapsed() {
            deadline += interval;
            run.warnings.insert("missed sampling deadline".into());
        }
        deadline = deadline.min(limit);
    }
    for (k, values) in history {
        if values.len() == run.samples as usize {
            if k.starts_with("birthday.") || k.starts_with("lilith.") || k == "system.used_mib" {
                run.metrics
                    .insert(format!("growth.{k}"), values.last().unwrap() - values[0]);
                run.metrics.insert(
                    format!("peak.{k}"),
                    values.iter().copied().fold(f64::NEG_INFINITY, f64::max),
                );
            }
            run.metrics.insert(k, median(&values));
        }
    }
    for (k, (v, covered)) in rates {
        if covered < run.elapsed_s - 1e-6 {
            run.metrics.insert(format!("{k}_partial"), v / covered);
            run.metrics.insert(format!("{k}_coverage_s"), covered);
        } else {
            run.metrics.insert(k, v / covered);
        }
    }
    out.flush()?;
    if let Some(v) = peak() {
        run.metrics.insert("observer.peak_rss_mib".into(), v);
    }
    run.metrics.insert(
        "observer.measured_cpu_pct".into(),
        100. * (cpu()? - start_cpu) / origin.elapsed().as_secs_f64(),
    );
    Ok(run)
}
fn bounded(s: &str, min: u64, max: u64) -> Result<u64> {
    let n = s.parse()?;
    if !(min..=max).contains(&n) {
        return Err(format!("expected {min}..{max}").into());
    }
    Ok(n)
}
pub fn capture(baseline: bool, file: &str, options: &[String]) -> Result<Report> {
    let mut plan = Plan {
        seconds: 60,
        interval_ms: 5000,
        scenario: "warm-idle".into(),
        profile: "development-idle".into(),
        conditions: String::new(),
        kernel: fs::read_to_string("/proc/sys/kernel/osrelease")?
            .trim()
            .into(),
        // SAFETY: sysconf takes no pointers.
        hz: unsafe { libc::sysconf(libc::_SC_CLK_TCK) }.try_into()?,
        cores: std::thread::available_parallelism()?.get(),
        mem_total_kib: 0,
        swap_total_kib: None,
    };
    let mut revision = String::new();
    let mut delay_s = 0;
    let mut repeat = if baseline { 3 } else { 1 };
    let mut sandbox = None;
    for pair in options.chunks(2) {
        let [k, v] = pair else {
            return Err("missing option value".into());
        };
        match k.as_str() {
            "--seconds" => plan.seconds = bounded(v, 1, 86400)?,
            "--interval-ms" => plan.interval_ms = bounded(v, 100, 3600000)?,
            "--repeat" => repeat = bounded(v, 1, 100)?,
            "--delay" => delay_s = bounded(v, 0, 86400)?,
            "--scenario" => plan.scenario = v.clone(),
            "--profile" => plan.profile = v.clone(),
            "--conditions" => plan.conditions = v.clone(),
            "--revision" => revision = v.clone(),
            "--sandbox-root" => sandbox = Some(v.parse::<u32>()?),
            _ => return Err(format!("unknown option {k}").into()),
        }
    }
    if !matches!(
        plan.profile.as_str(),
        "clean-idle" | "development-idle" | "sandbox" | "diagnostic"
    ) || (plan.profile == "sandbox") != sandbox.is_some()
    {
        return Err("invalid profile or missing/unexpected --sandbox-root".into());
    }
    if !matches!(
        plan.scenario.as_str(),
        "cold-idle" | "warm-idle" | "panels" | "panzoom" | "fullscreen" | "theme" | "soak"
    ) {
        return Err("invalid scenario".into());
    }
    if plan.scenario == "cold-idle" && repeat != 1 {
        return Err("use one cold capture per independent session".into());
    }
    if baseline && (revision.is_empty() || plan.conditions.is_empty()) {
        return Err("baseline requires --revision and --conditions".into());
    }
    plan.interval_ms = plan.interval_ms.min(plan.seconds * 1000);
    if plan.seconds * 1000 / plan.interval_ms > 20000 {
        return Err("increase interval (max 20000 intervals/run)".into());
    }
    let mut out = BufWriter::new(
        OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(file)?,
    );
    sleep(Duration::from_secs(delay_s));
    let unix_s = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
    let mut graphics = Graphics::default();
    let system = System::sample(Path::new("/proc"), Path::new("/sys"), &mut graphics)?;
    plan.mem_total_kib = *system
        .memory_kib
        .get("MemTotal")
        .ok_or("missing MemTotal")?;
    plan.swap_total_kib = system.memory_kib.get("SwapTotal").copied();
    let root = if let Some(pid) = sandbox {
        let inv = Inventory::scan(Path::new("/proc"), &graphics, None)?;
        Some((pid, inv.processes.get(&pid).ok_or("unknown root")?.start))
    } else {
        None
    };
    let mut report = Report {
        schema: 1,
        version: env!("CARGO_PKG_VERSION").into(),
        revision,
        unix_s,
        delay_s,
        plan,
        runs: vec![],
    };
    // Stream full inventories, never accumulate a process tree per sample in memory.
    out.write_all(b"{\"samples\":[\n")?;
    for n in 0..repeat {
        let run = measure(&report.plan, root, n, &mut out)?;
        report.runs.push(run);
    }
    if report.plan.profile == "clean-idle"
        && report.runs.iter().any(|r| {
            !r.warnings.is_empty()
                || r.conditions != report.runs[0].conditions
                || r.conditions
                    .iter()
                    .any(|s| s.starts_with("development=") || s.starts_with("external="))
        })
    {
        eprintln!("clean-idle guard failed, retaining as diagnostic");
        report.plan.profile = "diagnostic".into();
    }
    let summary = serde_json::to_vec(&report)?;
    out.write_all(b"],\n")?;
    out.write_all(&summary[1..])?;
    out.flush()?;
    Ok(report)
}
