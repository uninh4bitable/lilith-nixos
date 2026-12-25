//! lilithctl: talk to the Lilith control socket.
//!
//!   lilithctl <request> [args...]   send one request, print the reply
//!   lilithctl subscribe             stream state and camera events
//!
//! Requests are documented in compositor/lilith/patches (src/ipc.h) and docs/LILITH.md.
//! Exit status: 0 ok or JSON reply, 1 "err" reply, 2 usage, 3 unavailable.

use std::env;
use std::ffi::OsString;
use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "usage: lilithctl [--socket PATH] <request> [args...]
requests: subscribe | state | activewindow
          focus APP_ID | place X Y W H (geometry of the next new window)
          close | fullscreen | home | zoomfit | zoomreset | zoom DELTA
          camera [--output NAME] | camera-goto X Y ZOOM [--output NAME]
          visit X Y ZOOM [OUTPUT] | visit stay|back
          nexus [link|unlink|dissolve|fold|unfold|toggle|focus|name] (docs/NEXUS.md)
          wormhole [here|cancel|close ID|send ID END WINDOW] (docs/WORMHOLES.md)
          abyss [send N [ID]|call N|bring ID|APP_ID|orbit] (docs/ABYSS.md)
          tether [reach|link ID ID|cut ID|haul [ID]|follow [ID]] (docs/TETHERS.md)
          chronos [windows|undo|redo|propose|preview|confirm|cancel|point] (docs/CHRONOS.md)
          dpms on|off|toggle | animations on|off|toggle|SCALE | spawn CMD
          reload-colors | reload-cursor | wallpaper PATH|none | realwall on|off|ring|planet|eye|reactive|spin|normal|inverted...
          debug (window internals, for bug reports)";

/// Socket path: $LILITH_SOCKET, else the one for $WAYLAND_DISPLAY, else the only
/// lilith.*.sock in $XDG_RUNTIME_DIR (scripts started outside the session's environment).
fn socket_path() -> Option<PathBuf> {
    if let Some(p) = env::var_os("LILITH_SOCKET").filter(|p| !p.is_empty()) {
        return Some(PathBuf::from(p));
    }
    let runtime = PathBuf::from(env::var_os("XDG_RUNTIME_DIR")?);
    if let Some(display) = env::var_os("WAYLAND_DISPLAY").filter(|d| !d.is_empty()) {
        let mut name = OsString::from("lilith.");
        name.push(display);
        name.push(".sock");
        let p = runtime.join(name);
        if p.exists() {
            return Some(p);
        }
    }
    let mut found = fs::read_dir(&runtime)
        .ok()?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("lilith.") && n.ends_with(".sock"))
        });
    let first = found.next()?;
    found.next().is_none().then_some(first)
}

fn run(args: Vec<String>) -> Result<ExitCode, String> {
    let mut args = args.into_iter().peekable();
    let mut socket = None;
    if args.peek().is_some_and(|a| a == "--socket") {
        args.next();
        socket = Some(PathBuf::from(args.next().ok_or(USAGE)?));
    }
    let request: Vec<String> = args.collect();
    if request.is_empty() || request[0] == "-h" || request[0] == "--help" {
        println!("{USAGE}");
        return Ok(ExitCode::from(if request.is_empty() { 2 } else { 0 }));
    }
    let line = request_line(&request)?;
    let path = socket
        .or_else(socket_path)
        .ok_or("lilith is not running (no control socket found)")?;
    let stream = UnixStream::connect(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut reader = send(stream, &line)?;
    let stdout = io::stdout();
    let mut out = stdout.lock();
    let mut reply = String::new();
    if request[0] == "subscribe" {
        loop {
            reply.clear();
            match reader.read_line(&mut reply) {
                Ok(0) => return Ok(ExitCode::SUCCESS),
                Ok(_) => {
                    // A closed pipe (`lilithctl subscribe | head`) ends the stream quietly.
                    if out
                        .write_all(reply.as_bytes())
                        .and_then(|_| out.flush())
                        .is_err()
                    {
                        return Ok(ExitCode::SUCCESS);
                    }
                }
                Err(e) => return Err(e.to_string()),
            }
        }
    }
    if request[0] == "debug" {
        // A multi-line text dump, closed by a line "end".
        loop {
            reply.clear();
            if reader.read_line(&mut reply).map_err(|e| e.to_string())? == 0 {
                return Err("no reply (compositor closed the connection)".into());
            }
            if reply.trim_end() == "end" {
                return Ok(ExitCode::SUCCESS);
            }
            if let Some(why) = reply.strip_prefix("err") {
                eprintln!("lilithctl: {}", why.trim());
                return Ok(ExitCode::from(1));
            }
            out.write_all(reply.as_bytes()).map_err(|e| e.to_string())?;
        }
    }
    let reply = read_reply(&mut reader)?;
    if reply != "ok" && !reply.starts_with("err") {
        let _ = writeln!(out, "{reply}");
    }
    Ok(reply_status(&reply))
}

fn request_line(request: &[String]) -> Result<String, String> {
    let required = match request[0].as_str() {
        "camera" => 1,
        "camera-goto" => 4,
        _ => return Ok(request.join(" ")),
    };
    let args = request.get(..required).ok_or(USAGE)?;
    let mut line = args.join(" ");
    match &request[required..] {
        [] => {}
        [flag, name] if flag == "--output" && !name.trim().is_empty() => {
            line.push(' ');
            line.push_str(name);
        }
        _ => return Err(USAGE.into()),
    }
    Ok(line)
}

fn send<S: Read + Write>(mut stream: S, line: &str) -> Result<BufReader<S>, String> {
    if line.contains(['\n', '\r', '\0']) {
        return Err("a request is one line".into());
    }
    stream
        .write_all(format!("{line}\n").as_bytes())
        .map_err(|e| e.to_string())?;
    Ok(BufReader::new(stream))
}

fn read_reply(reader: &mut impl BufRead) -> Result<String, String> {
    let mut reply = String::new();
    reader.read_line(&mut reply).map_err(|e| e.to_string())?;
    if reply.trim_end().is_empty() {
        return Err("no reply (compositor closed the connection)".into());
    }
    reply.truncate(reply.trim_end().len());
    Ok(reply)
}

fn reply_status(reply: &str) -> ExitCode {
    if let Some(why) = reply.strip_prefix("err") {
        eprintln!("lilithctl: {}", why.trim_start());
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

fn main() -> ExitCode {
    match run(env::args().skip(1).collect()) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("lilithctl: {e}");
            ExitCode::from(3)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::fd::OwnedFd;

    fn exchange(args: &[&str], reply: &str) -> (String, ExitCode) {
        let args: Vec<_> = args.iter().map(|s| s.to_string()).collect();
        let (a, b) = UnixStream::pair().unwrap();
        let mut server = BufReader::new(fs::File::from(OwnedFd::from(a)));
        let mut client = send(
            fs::File::from(OwnedFd::from(b)),
            &request_line(&args).unwrap(),
        )
        .unwrap();
        let mut line = String::new();
        server.read_line(&mut line).unwrap();
        writeln!(server.get_mut(), "{reply}").unwrap();
        (line, reply_status(&read_reply(&mut client).unwrap()))
    }

    #[test]
    fn joins_arguments_into_one_request_line() {
        assert_eq!(
            exchange(&["spawn", "ghostty", "-e", "true"], "ok"),
            ("spawn ghostty -e true\n".into(), ExitCode::SUCCESS)
        );
    }

    #[test]
    fn err_reply_is_exit_1() {
        assert_eq!(
            exchange(&["focus", "nothing"], "err none").1,
            ExitCode::from(1)
        );
    }

    #[test]
    fn camera_output_syntax() {
        assert_eq!(
            exchange(&["camera", "--output", "DP-1"], "{}").0,
            "camera DP-1\n"
        );
        assert_eq!(
            exchange(
                &["camera-goto", "-4", "2", "0.75", "--output", "DP-1"],
                "ok"
            )
            .0,
            "camera-goto -4 2 0.75 DP-1\n"
        );
    }

    #[test]
    fn rejects_multiline_requests() {
        assert!(send(io::Cursor::new(Vec::new()), "spawn a\nquit").is_err());
    }
}
