//! Birthday Display Engine: Night Light and colour profiles for Birthday on Lilith.
//!
//! `birthday-display` (or `birthday-display daemon`) runs the engine; every other subcommand talks to
//! the running engine over its socket, the same way the shell does.

mod color;
mod config;
mod daemon;
mod engine;
mod schedule;
mod wayland;

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::process::ExitCode;
use std::time::Duration;

const USAGE: &str = "usage: birthday-display [daemon]
       birthday-display status
       birthday-display toggle
       birthday-display hold on|off|release
       birthday-display set '<json patch>'    e.g. '{\"nightLight\":{\"mode\":\"auto\"}}'
       birthday-display defaults
       birthday-display reset                 neutral output now (emergency)
       birthday-display retry                 re-claim gamma control after another client let go";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().map_or("daemon", String::as_str);
    let request = match cmd {
        "daemon" => return run_daemon(),
        "-h" | "--help" | "help" => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        "-V" | "--version" => {
            println!("birthday-display {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        "status" => serde_json::json!({"cmd": "get"}),
        "toggle" | "defaults" | "reset" | "retry" => serde_json::json!({"cmd": cmd}),
        "hold" => match args.get(1).map(String::as_str) {
            Some(s @ ("on" | "off" | "release")) => serde_json::json!({"cmd": "hold", "state": s}),
            _ => return usage(),
        },
        "set" => match args
            .get(1)
            .and_then(|p| serde_json::from_str::<serde_json::Value>(p).ok())
        {
            Some(patch) if patch.is_object() => serde_json::json!({"cmd": "set", "patch": patch}),
            _ => return usage(),
        },
        _ => return usage(),
    };
    match send(&request) {
        Ok(reply) => {
            println!("{reply}");
            if reply.contains("\"type\":\"error\"") {
                ExitCode::FAILURE
            } else {
                ExitCode::SUCCESS
            }
        }
        Err(e) if cmd == "reset" => {
            // No engine: the compositor already shows identity (gamma dies with its client).
            eprintln!(
                "birthday-display: engine not reachable ({e}); the output is already neutral"
            );
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("birthday-display: {e}");
            ExitCode::FAILURE
        }
    }
}

fn usage() -> ExitCode {
    eprintln!("{USAGE}");
    ExitCode::from(2)
}

fn run_daemon() -> ExitCode {
    let paths = match daemon::Paths::from_env() {
        Ok(p) => p,
        Err(e) => {
            eprintln!("birthday-display: {e}");
            return ExitCode::FAILURE;
        }
    };
    let mut d = match daemon::Daemon::new(paths) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("birthday-display: {e}");
            return ExitCode::FAILURE;
        }
    };
    match d.run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("birthday-display: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Sends one request; the reply is the first line the engine writes back after it.
fn send(request: &serde_json::Value) -> Result<String, String> {
    let paths = daemon::Paths::from_env()?;
    let mut stream = UnixStream::connect(&paths.socket)
        .map_err(|e| format!("{}: {e}", paths.socket.display()))?;
    stream
        .set_read_timeout(Some(Duration::from_secs(3)))
        .map_err(|e| e.to_string())?;
    let mut reader = BufReader::new(stream.try_clone().map_err(|e| e.to_string())?);
    // The engine greets every client with its state; skip it unless that is what we asked for.
    let mut greeting = String::new();
    reader.read_line(&mut greeting).map_err(|e| e.to_string())?;
    if request.get("cmd").and_then(|c| c.as_str()) == Some("get") {
        return Ok(greeting.trim_end().to_owned());
    }
    writeln!(stream, "{request}").map_err(|e| e.to_string())?;
    let mut reply = String::new();
    reader.read_line(&mut reply).map_err(|e| e.to_string())?;
    Ok(reply.trim_end().to_owned())
}
