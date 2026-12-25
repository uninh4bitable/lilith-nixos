use crate::linux::{Inventory, System, difference, same};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub type Metrics = BTreeMap<String, f64>;

#[derive(Default, Serialize, Deserialize)]
pub struct Run {
    pub elapsed_s: f64,
    pub samples: u64,
    pub metrics: Metrics,
    pub conditions: BTreeSet<String>,
    pub warnings: BTreeSet<String>,
    /// Caffeine states seen in this run ("on", "off", "unknown"); empty in older captures. Kept apart
    /// from `conditions` so captures from before it stay comparable.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub caffeine: BTreeSet<String>,
}
pub fn median(v: &[f64]) -> f64 {
    let mut v = v.to_vec();
    v.sort_by(f64::total_cmp);
    (v[v.len() / 2] + v[(v.len() - 1) / 2]) / 2.
}
pub fn gauges(s: &System, i: &Inventory) -> Metrics {
    let mut m = Metrics::new();
    for (name, a, b) in [
        ("used", "MemTotal", "MemAvailable"),
        ("swap", "SwapTotal", "SwapFree"),
    ] {
        if let Some(v) = difference(&s.memory_kib, a, b) {
            m.insert(format!("system.{name}_mib"), v as f64 / 1024.);
        }
    }
    for k in [
        "Slab",
        "SUnreclaim",
        "PageTables",
        "KernelStack",
        "Shmem",
        "Cached",
    ] {
        if let Some(v) = s.memory_kib.get(k) {
            m.insert(format!("system.{k}_mib"), *v as f64 / 1024.);
        }
    }
    for (k, v) in &s.zram_bytes {
        m.insert(format!("{k}_mib"), *v as f64 / 1048576.);
    }
    let groups: BTreeSet<_> = i.processes.values().map(|p| p.group).collect();
    for g in groups {
        let ps: Vec<_> = i.processes.values().filter(|p| p.group == g).collect();
        m.insert(format!("{g}.processes"), ps.len() as f64);
        m.insert(
            format!("{g}.threads"),
            ps.iter().map(|p| p.threads).sum::<u64>() as f64,
        );
        if let Some(n) = ps.iter().map(|p| p.fds).sum::<Option<usize>>() {
            m.insert(format!("{g}.fds"), n as f64);
        }
        for k in ["Pss", "Rss", "Uss", "Shared", "SwapPss"] {
            let values: Vec<_> = ps.iter().filter_map(|p| p.memory_kib.get(k)).collect();
            if !values.is_empty() {
                let suffix = if values.len() == ps.len() {
                    ""
                } else {
                    "_partial"
                };
                m.insert(
                    format!("{g}.{}_mib{suffix}", k.to_lowercase()),
                    values.into_iter().sum::<u64>() as f64 / 1024.,
                );
            }
        }
    }
    m.insert("inventory.skipped".into(), i.skipped as f64);
    m.insert(
        "inventory.no_pss".into(),
        i.processes
            .values()
            .filter(|p| !p.memory_kib.contains_key("Pss"))
            .count() as f64,
    );
    for client in i.clients.values() {
        let g = owner(i, &client.owners);
        for (k, v) in &client.counters {
            if let Some(k) = k.strip_suffix("_bytes") {
                *m.entry(format!("{g}.{k}_mib")).or_default() += *v as f64 / 1048576.;
            }
        }
    }
    m
}
fn owner(i: &Inventory, pids: &[u32]) -> &'static str {
    let first = i.processes[&pids[0]].group;
    if pids.iter().all(|id| i.processes[id].group == first) {
        first
    } else {
        "shared-client"
    }
}

pub fn activity(prev: &Inventory, now: &Inventory, hz: f64, dt: f64) -> Metrics {
    let mut m = Metrics::new();
    for (id, b) in &now.processes {
        let Some(a) = prev.processes.get(id).filter(|a| same(a, b)) else {
            continue;
        };
        for (k, end, start) in [
            ("cpu_pct", b.ticks, a.ticks),
            ("reaped_cpu_pct", b.reaped_ticks, a.reaped_ticks),
        ] {
            if let Some(d) = end.checked_sub(start) {
                *m.entry(format!("{}.{k}", b.group)).or_default() += 100. * d as f64 / hz / dt;
            }
        }
    }
    for (key, b) in &now.clients {
        let Some(a) = prev.clients.get(key) else {
            continue;
        };
        if !b
            .owners
            .iter()
            .any(|pid| a.owners.contains(pid) && same(&prev.processes[pid], &now.processes[pid]))
        {
            continue;
        }
        let g = owner(now, &b.owners);
        for (k, v) in &b.counters {
            if let Some(engine) = k.strip_suffix("_ns") {
                if let Some(d) = a.counters.get(k).and_then(|start| v.checked_sub(*start)) {
                    *m.entry(format!("{g}.{engine}_pct")).or_default() += d as f64 / 1e7 / dt;
                }
            }
        }
    }
    m
}
pub fn global_rates(m: &mut Metrics, a: &System, b: &System, elapsed: f64) {
    let delta = |k: &str| b.events.get(k)?.checked_sub(*a.events.get(k)?);
    if let (Some(busy), Some(total)) =
        (delta("busy_ticks"), delta("total_ticks").filter(|v| *v > 0))
    {
        m.insert("system.busy_pct".into(), busy as f64 * 100. / total as f64);
    }
    for k in ["ctxt", "intr", "processes", "softirq"] {
        if let Some(v) = delta(k) {
            m.insert(format!("system.{k}_s"), v as f64 / elapsed);
        }
    }
    for (k, v) in &b.pressure_us {
        if let Some(d) = a.pressure_us.get(k).and_then(|start| v.checked_sub(*start)) {
            m.insert(format!("psi.{k}_pct"), d as f64 / 1e4 / elapsed);
        }
    }
    for (k, v) in &b.rc6_ms {
        if let Some(d) = a.rc6_ms.get(k).and_then(|start| v.checked_sub(*start)) {
            m.insert(format!("intel.{k}.rc6_pct"), d as f64 / 10. / elapsed);
        }
    }
}
impl Run {
    pub fn continuity(&mut self, a: &Inventory, b: &Inventory) {
        for (id, p) in &a.processes {
            if matches!(p.group, "birthday" | "lilith")
                && !b.processes.get(id).is_some_and(|q| same(p, q))
            {
                self.warnings
                    .insert(format!("{} identity changed", p.group));
            }
        }
    }
    pub fn observe(&mut self, s: &System, i: &Inventory) {
        self.samples += 1;
        if let Some(c) = s.shell.get("caffeine") {
            self.caffeine.insert(c.clone());
            // An inhibitor that comes or goes changes the shell's windows, threads and the
            // compositor's descriptors mid-run.
            if self.caffeine.len() > 1 {
                self.warnings.insert("caffeine changed".into());
            }
        }
        for (k, v) in s.power.iter().chain(&s.gpu) {
            self.conditions.insert(format!("{k}={v}"));
        }
        if i.processes
            .values()
            .any(|p| p.name == "birthday-sentinel" && p.group != "observer")
        {
            self.warnings.insert("concurrent observer".into());
        }
        let mut bg = BTreeMap::new();
        for p in i.processes.values() {
            if matches!(p.group, "external" | "development") {
                *bg.entry(format!("{}={}", p.group, p.name)).or_insert(0) += 1;
            }
        }
        for (key, n) in bg {
            self.conditions.insert(format!("{key}×{n}"));
        }
        for g in ["birthday", "lilith"] {
            if i.processes.values().filter(|p| p.group == g).count() != 1 {
                self.warnings.insert(format!("expected one {g}"));
            }
        }
        if i.missed_drm > 0 {
            self.warnings.insert("unreadable Intel client".into());
        }
    }
}
