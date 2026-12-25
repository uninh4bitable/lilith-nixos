use crate::{Result, capture::Report, metrics::median};
use std::collections::BTreeSet;
fn keys(r: &Report) -> BTreeSet<&str> {
    r.runs
        .iter()
        .flat_map(|run| run.metrics.keys().map(String::as_str))
        .collect()
}
fn values(r: &Report, k: &str) -> Vec<f64> {
    r.runs
        .iter()
        .filter_map(|run| run.metrics.get(k).copied())
        .collect()
}
fn stats(v: &[f64]) -> (f64, f64) {
    let m = median(v);
    (
        m,
        median(&v.iter().map(|x| (x - m).abs()).collect::<Vec<_>>()),
    )
}
pub fn show(r: &Report, all: bool) {
    println!("# Birthday Sentinel v{} · schema {}\n", r.version, r.schema);
    let p = &r.plan;
    println!(
        "{} / {} · {} × {} s · interval {} ms · delay {} s  ",
        p.profile,
        p.scenario,
        r.runs.len(),
        p.seconds,
        p.interval_ms,
        r.delay_s
    );
    println!(
        "{} · {} · Unix {} · kernel {}\n",
        r.revision, p.conditions, r.unix_s, p.kernel
    );
    for (i, run) in r.runs.iter().enumerate() {
        println!(
            "- Run {} · {:.3} s · {} samples · {:?}",
            i + 1,
            run.elapsed_s,
            run.samples,
            run.warnings
        );
        if all {
            println!("  - {:?}", run.conditions);
        }
        if !run.caffeine.is_empty() {
            println!("  - caffeine {}", states(&run.caffeine));
        }
    }
    println!("\nMetric | Median | MAD | Runs\n---|---:|---:|---:");
    for k in keys(r) {
        if !all
            && ![
                "system.used_mib",
                "system.busy_pct",
                "observer.measured_cpu_pct",
                "observer.peak_rss_mib",
                "inventory.no_pss",
            ]
            .contains(&k)
            && !k.ends_with(".pss_mib")
            && !k.ends_with(".cpu_pct")
        {
            continue;
        }
        let v = values(r, k);
        let (m, d) = stats(&v);
        println!("{k} | {m:.4} | {d:.4} | {}", v.len());
    }
    if r.runs.len() < 3 {
        println!("\nExploratory only (<3 runs).");
    }
    println!(
        "\nGlobal RAM includes observer and background. PSS partial = readable subset. CPU is % of one core except system.busy. Growth = last minus first. GPU counters are client activity, not presentations."
    );
}

#[derive(PartialEq, Debug)]
enum Status {
    Regression,
    Improvement,
    Stable,
}
fn decision(a: (f64, f64), b: (f64, f64), floor: f64, relative: f64, lower_bad: bool) -> Status {
    let delta = (b.0 - a.0) * if lower_bad { -1. } else { 1. };
    let threshold = floor.max(a.0.abs() * relative).max(3. * a.1.max(b.1));
    if delta > threshold {
        Status::Regression
    } else if delta < -threshold {
        Status::Improvement
    } else {
        Status::Stable
    }
}
fn rule(k: &str) -> Option<f64> {
    if k.contains("partial") || k.contains("observer.") {
        return None;
    }
    if k == "system.used_mib" {
        return Some(32.);
    }
    if k == "system.busy_pct" || k.ends_with("rc6_pct") {
        return Some(1.);
    }
    if !(k.contains("lilith.")
        || k.contains("birthday.")
        || k.contains("auxiliary.")
        || k.contains("xwayland."))
    {
        return None;
    }
    if k.ends_with("pss_mib") || k.ends_with("uss_mib") || k.contains("drm-resident-") {
        Some(4.)
    } else if k.ends_with("cpu_pct") || k.ends_with("render_pct") {
        Some(0.5)
    } else if k.ends_with(".threads") || k.ends_with(".fds") {
        Some(2.)
    } else {
        None
    }
}
fn states(s: &BTreeSet<String>) -> String {
    s.iter().map(String::as_str).collect::<Vec<_>>().join("+")
}
/// Caffeine states across a capture; empty for captures that predate the record.
fn caffeine(r: &Report) -> BTreeSet<String> {
    r.runs
        .iter()
        .flat_map(|run| run.caffeine.iter().cloned())
        .collect()
}
/// Both recorded: the same single known state. One side unrecorded: no claim either way.
fn caffeine_compatible(a: &BTreeSet<String>, b: &BTreeSet<String>) -> bool {
    a.is_empty() || b.is_empty() || (a == b && a.len() == 1 && !a.contains("unknown"))
}
fn compatible(a: &Report, b: &Report) -> bool {
    let p = &a.plan;
    let expected = &a.runs[0].conditions;
    a.plan == b.plan
        && a.version == b.version
        && p.profile != "diagnostic"
        && !p.conditions.trim().is_empty()
        && caffeine_compatible(&caffeine(a), &caffeine(b))
        && a.runs.iter().chain(&b.runs).all(|r| {
            r.warnings.is_empty()
                && r.conditions == *expected
                && r.samples >= 2
                && r.elapsed_s >= p.seconds as f64
                && r.elapsed_s <= p.seconds as f64 * 1.05
        })
}
pub fn pool(paths: &str) -> Result<Report> {
    let mut list = paths.split(',');
    let mut r = Report::load(list.next().unwrap())?;
    let mut seen = BTreeSet::from([r.unix_s]);
    for path in list {
        let b = Report::load(path)?;
        if !seen.insert(b.unix_s) {
            return Err("duplicate capture".into());
        }
        if r.plan != b.plan || r.version != b.version || r.revision != b.revision {
            return Err("incompatible pool".into());
        }
        r.runs.extend(b.runs);
    }
    Ok(r)
}
pub fn compare(a: &Report, b: &Report, relative: f64) -> u8 {
    println!(
        "# {} → {} · {} / {}\n",
        a.revision, b.revision, a.plan.profile, a.plan.scenario
    );
    let compatible = compatible(a, b);
    let (ca, cb) = (caffeine(a), caffeine(b));
    if !ca.is_empty() || !cb.is_empty() {
        let show = |c: &BTreeSet<String>| {
            if c.is_empty() {
                "unrecorded".to_string()
            } else {
                states(c)
            }
        };
        println!("Caffeine: before {} · after {}\n", show(&ca), show(&cb));
    }
    if !compatible {
        println!("Incompatible conditions or warnings. Inspect both reports.\n");
    }
    let mut regression = false;
    let mut incomplete = false;
    println!("Metric | Before ± MAD | After ± MAD | Δ | Δ % | Result\n---|---:|---:|---:|---:|---");
    for &k in keys(a).union(&keys(b)) {
        let av = values(a, k);
        let bv = values(b, k);
        // Host counters include unrelated applications outside the headless session.
        let gate = if a.plan.profile == "sandbox"
            && (k.starts_with("system.") || k.starts_with("intel."))
        {
            None
        } else {
            rule(k)
        };
        if av.len() != a.runs.len() || bv.len() != b.runs.len() {
            println!(
                "{k} | {}/{} runs | {}/{} runs | — | — | Insufficient",
                av.len(),
                a.runs.len(),
                bv.len(),
                b.runs.len()
            );
            incomplete |= gate.is_some();
            continue;
        }
        let x = stats(&av);
        let y = stats(&bv);
        let delta = y.0 - x.0;
        let percent = if x.0 == 0. {
            "—".into()
        } else {
            format!("{:+.2}", delta / x.0.abs() * 100.)
        };
        let result = if !compatible {
            "Incompatible".into()
        } else if av.len().min(bv.len()) < 3 {
            "Insufficient".into()
        } else if let Some(floor) = gate {
            let status = decision(x, y, floor, relative, k.ends_with("rc6_pct"));
            regression |= status == Status::Regression;
            format!("{status:?}")
        } else {
            "informational".into()
        };
        println!(
            "{k} | {:.4} ± {:.4} | {:.4} ± {:.4} | {delta:+.4} | {percent} | {result}",
            x.0, x.1, y.0, y.1
        );
    }
    for k in [
        "system.used_mib",
        "lilith.pss_mib",
        "birthday.pss_mib",
        "birthday.cpu_pct",
        "lilith.cpu_pct",
    ] {
        if values(a, k).is_empty() || values(b, k).is_empty() {
            println!("\nInsufficient coverage for {k}");
            incomplete = true;
        }
    }
    if !compatible || a.runs.len().min(b.runs.len()) < 3 || incomplete {
        3
    } else if regression {
        1
    } else {
        0
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn robust_thresholds() {
        assert_eq!(stats(&[10., 12., 1000.]), (12., 2.));
        assert_eq!(
            decision((10., 4.), (20., 1.), 4., 0.05, false),
            Status::Stable
        );
        assert_eq!(
            decision((100., 0.), (104., 0.), 2., 0.05, false),
            Status::Stable
        );
        assert_eq!(
            decision((0., 0.), (5., 0.), 4., 0.05, false),
            Status::Regression
        );
        assert_eq!(
            decision((95., 0.), (87., 0.), 1., 0.05, true),
            Status::Regression
        );
    }
}
#[cfg(test)]
mod caffeine_tests {
    use super::*;
    fn set(v: &[&str]) -> BTreeSet<String> {
        v.iter().map(|s| s.to_string()).collect()
    }
    #[test]
    fn caffeine_rules() {
        let (none, on, off) = (set(&[]), set(&["on"]), set(&["off"]));
        assert!(
            caffeine_compatible(&none, &on),
            "older reference stays comparable"
        );
        assert!(caffeine_compatible(&on, &none));
        assert!(caffeine_compatible(&on, &on));
        assert!(!caffeine_compatible(&on, &off));
        assert!(!caffeine_compatible(&set(&["unknown"]), &set(&["unknown"])));
        assert!(!caffeine_compatible(
            &set(&["off", "on"]),
            &set(&["off", "on"])
        ));
        assert_eq!(states(&set(&["on", "off"])), "off+on");
    }
}
