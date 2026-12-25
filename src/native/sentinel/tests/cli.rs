use serde_json::{Value, json};
use std::{fs, os::unix::fs::PermissionsExt, process::Command};

fn cli(args: &[&str]) -> i32 {
    let out = Command::new(env!("CARGO_BIN_EXE_birthday-sentinel"))
        .args(args)
        .output()
        .unwrap();
    out.status.code().unwrap()
}

#[test]
fn private_capture_round_trip_and_no_overwrite() {
    let path = std::env::temp_dir().join(format!("sentinel-smoke-{}.json", std::process::id()));
    let p = path.to_str().unwrap();
    assert_eq!(
        cli(&["bench", p, "--seconds", "1", "--profile", "diagnostic"]),
        0
    );
    let data = fs::read(&path).unwrap();
    let capture: Value = serde_json::from_slice(&data).unwrap();
    assert_eq!(capture["schema"], 1);
    assert_eq!(capture["samples"].as_array().unwrap().len(), 2);
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(cli(&["report", p]), 0);
    assert_eq!(cli(&["report", &format!("{p},{p}")]), 2);
    assert_eq!(cli(&["bench", p, "--seconds", "1"]), 2);
    assert_eq!(fs::read(&path).unwrap(), data);
    fs::remove_file(path).unwrap();
}

#[test]
fn regression_exit_codes_and_missing_data() {
    let dir = std::env::temp_dir().join(format!("sentinel-compare-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = |n| dir.join(n).to_string_lossy().into_owned();
    let (a, b) = (path("a"), path("b"));
    let run = json!({"samples":13,"elapsed_s":60,"conditions":[],"warnings":[],"metrics":{
 "system.used_mib":900,"birthday.pss_mib":150,"lilith.pss_mib":50,"birthday.cpu_pct":0,"lilith.cpu_pct":0}});
    let mut candidate = json!({"schema":1,"version":"test","revision":"r1","unix_s":1,"delay_s":0,"plan":{
 "seconds":60,"interval_ms":5000,"scenario":"warm-idle","profile":"clean-idle","conditions":"static","kernel":"linux","hz":100,"cores":8,"mem_total_kib":5432100,"swap_total_kib":0},
 "runs":[run,run,run]});
    fs::write(&a, candidate.to_string()).unwrap();
    let check = |value: &Value, expected| {
        fs::write(&b, value.to_string()).unwrap();
        assert_eq!(cli(&["compare", &a, &b]), expected);
    };
    candidate["unix_s"] = json!(1000);
    check(&candidate, 0);
    candidate["runs"][0]["metrics"]["birthday.pss_mib"] = json!(190);
    check(&candidate, 0);
    candidate["runs"][1]["metrics"]["birthday.pss_mib"] = json!(185);
    check(&candidate, 1);
    candidate["plan"]["conditions"] = json!("video");
    check(&candidate, 3);
    candidate["plan"]["conditions"] = json!("static");
    candidate["runs"][1]["metrics"]
        .as_object_mut()
        .unwrap()
        .remove("birthday.pss_mib");
    check(&candidate, 3);
    candidate["runs"].as_array_mut().unwrap().truncate(1);
    check(&candidate, 3);
    candidate["schema"] = json!(99);
    check(&candidate, 2);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn delayed_full_report_matches_replay() {
    let path = std::env::temp_dir().join(format!("sentinel-delay-{}.json", std::process::id()));
    let bin = env!("CARGO_BIN_EXE_birthday-sentinel");
    let p = path.to_str().unwrap();
    let start = std::time::Instant::now();
    let out = Command::new(bin)
        .args([
            "baseline",
            p,
            "--full",
            "--delay",
            "1",
            "--seconds",
            "1",
            "--conditions",
            "fixture",
            "--revision",
            "test",
        ])
        .output()
        .unwrap();
    assert!(out.status.success());
    assert!(start.elapsed().as_secs() >= 4);
    let data: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(data["delay_s"], 1);
    assert_eq!(data["runs"].as_array().unwrap().len(), 3);
    let replay = Command::new(bin).args(["report", p]).output().unwrap();
    assert!(replay.status.success());
    assert_eq!(out.stdout, replay.stdout);
    fs::remove_file(path).unwrap();
}

#[test]
fn pulse_counts_short_children_by_name_only() {
    // Three 0.2 s children; sh then execs the last command itself, so that is no new child.
    let mut parent = Command::new("sh")
        .args([
            "-c",
            "sleep 0.3; for i in 1 2 3; do sleep 0.2; done; sleep 3",
        ])
        .spawn()
        .unwrap();
    // Start the window once the first child exists, however loaded the machine is.
    let children = format!("/proc/{0}/task/{0}/children", parent.id());
    for _ in 0..400 {
        if !fs::read_to_string(&children)
            .unwrap_or_default()
            .trim()
            .is_empty()
        {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let out = Command::new(env!("CARGO_BIN_EXE_birthday-sentinel"))
        .args([
            "pulse",
            &parent.id().to_string(),
            "--seconds",
            "1.5",
            "--interval-ms",
            "5",
        ])
        .output()
        .unwrap();
    parent.kill().unwrap();
    parent.wait().unwrap();
    assert!(out.status.success());
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["schema"], "pulse-1");
    // The first sleep was already running when the window opened: resident, not a spawn.
    assert_eq!(v["resident_children_start"], json!(["sleep"]), "{v}");
    assert_eq!(
        v["spawns"],
        json!([{ "comm": "sleep", "count": 3, "per_min": v["spawns"][0]["per_min"] }])
    );
    assert!(v["thread_switches"][0]["switches"].as_u64().unwrap() > 0);
    // Arguments never leave /proc: only names are reported.
    assert!(!String::from_utf8_lossy(&out.stdout).contains("0.2"));
    assert_eq!(cli(&["pulse", "999999999"]), 2);
}
