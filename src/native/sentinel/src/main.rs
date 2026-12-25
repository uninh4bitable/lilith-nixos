mod capture;
mod frames;
mod linux;
mod metrics;
mod pulse;
mod report;
mod stage;
use std::{env, process::ExitCode};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const HELP: &str = "birthday-sentinel
 reference DIR                wait for a clean desktop, then 3 x 60 s, 20 min and 5 min of pulse on the shell
 bench FILE | baseline FILE   [--full] [--seconds 60] [--repeat N] [--interval-ms 5000] [--delay SEC]
   --profile development-idle|clean-idle|sandbox|diagnostic [--sandbox-root PID]
   --scenario warm-idle|cold-idle|panels|panzoom|fullscreen|theme|soak
   --revision BUILD --conditions SETUP (required for baseline)
 detail FILE                 Markdown with process and memory tables
 report FILE[,FILE...]        Markdown
 compare BEFORE AFTER [--relative-pct 5]   0 clear, 1 regression, 2 error, 3 inconclusive
 frames PLOCK_TRACE_LOG       JSON pacing and presentation latency
 pulse PID [--seconds 60] [--interval-ms 2]   JSON: children started, switches per thread, CPU
Passive capture only. See docs/SENTINEL.md for scenario drivers.";
fn run() -> Result<u8> {
    let args: Vec<_> = env::args().skip(1).collect();
    match args.as_slice() {
        [] => println!("{HELP}"),
        [s] if s == "--help" || s == "-h" => println!("{HELP}"),
        [s, file, rest @ ..] if s == "bench" || s == "baseline" => {
            let full = rest.first().is_some_and(|v| v == "--full");
            let options = if full { &rest[1..] } else { rest };
            report::show(&capture::capture(s == "baseline", file, options)?, full)
        }
        [s, file] if s == "report" => report::show(&report::pool(file)?, true),
        [s, a, b, rest @ ..] if s == "compare" => {
            let rel = match rest {
                [] => 5.,
                [flag, n] if flag == "--relative-pct" => n.parse::<f64>()?,
                _ => return Err(HELP.into()),
            };
            if !rel.is_finite() || rel < 0. {
                return Err("invalid threshold".into());
            }
            return Ok(report::compare(
                &report::pool(a)?,
                &report::pool(b)?,
                rel / 100.,
            ));
        }
        [s, path] if s == "detail" => stage::detail(path)?,
        [s, dir] if s == "reference" => stage::run(dir)?,
        [s, rest @ ..] if s == "pulse" => pulse::run(rest)?,
        [s, file] if s == "frames" => println!(
            "{}",
            serde_json::to_string_pretty(&frames::frames(&std::fs::read_to_string(file)?)?)?
        ),
        _ => return Err(HELP.into()),
    }
    Ok(0)
}
fn main() -> ExitCode {
    match run() {
        Ok(code) => ExitCode::from(code),
        Err(e) => {
            eprintln!("sentinel: {e}");
            ExitCode::from(2)
        }
    }
}
