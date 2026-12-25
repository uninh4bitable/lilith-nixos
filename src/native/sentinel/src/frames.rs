//! The pace of the frames of tests/lilith/clients/plock, from its log.
use crate::Result;

pub fn frames(txt: &str) -> Result<serde_json::Value> {
    let mut latency = Vec::new();
    let mut intervals = Vec::new();
    let mut last = None;
    let mut discarded = None;
    let mut refresh = Vec::new();
    for l in txt.lines() {
        let mut parts = l.split_whitespace();
        match parts.next() {
            Some("presented") => {
                let t = parts.next().ok_or("timestamp")?.parse::<f64>()?;
                let lag = parts.next().ok_or("latency")?.parse::<f64>()?;
                let ns = parts.next().ok_or("refresh")?.parse::<u32>()?;
                if !t.is_finite() || !lag.is_finite() || lag < 0. || last.is_some_and(|v| t < v) {
                    return Err("invalid timestamps".into());
                }
                if let Some(v) = last {
                    intervals.push(t - v);
                }
                last = Some(t);
                latency.push(lag);
                if ns != 0 {
                    refresh.push(ns as f64 / 1e6);
                }
            }
            Some("discarded") => {
                discarded = Some(parts.next().ok_or("discard count")?.parse::<u64>()?)
            }
            _ => {}
        }
    }
    if intervals.is_empty() {
        return Err("insufficient wp_presentation samples".into());
    }
    fn distribution(mut v: Vec<f64>) -> serde_json::Value {
        if v.is_empty() {
            return serde_json::Value::Null;
        }
        v.sort_by(f64::total_cmp);
        let q = |p: usize| v[(p * v.len()).div_ceil(100) - 1];
        serde_json::json!({"n":v.len(),"p50":q(50),"p95":q(95),"p99":q(99),"max":q(100)})
    }
    Ok(
        serde_json::json!({"schema":1,"source":"plock/wp_presentation","discarded":discarded,"commit_to_present_ms":distribution(latency),"interval_ms":distribution(intervals),"refresh_ms":distribution(refresh)}),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn feedback_only() {
        assert!(frames("callback 1\ncallback 2").is_err());
        assert!(frames("presented 10 -1 0").is_err());
        let v =
            frames("presented 10 4 0\npresented 17 3 0\npresented 33 5 0\ndiscarded 2").unwrap();
        assert_eq!(v["interval_ms"]["p95"], 16.);
        assert_eq!(v["commit_to_present_ms"]["p50"], 4.);
        assert_eq!(v["discarded"], 2);
        assert!(v["refresh_ms"].is_null());
    }
}
