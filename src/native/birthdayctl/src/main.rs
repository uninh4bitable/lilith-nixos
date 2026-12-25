//! `birthdayctl calendar …` and `birthdayctl art trim`: the events of the calendar and the edges of
//! an album cover, for the shell. It answers in JSON.
mod art;
mod calendar;

use calendar::{Calendar, Event};
use serde_json::{Value, json};
use std::{path::Path, process::ExitCode};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

const USAGE: &str = "usage: birthdayctl calendar init | list-today | notify
       birthdayctl calendar list-range --start YYYY-MM-DD --end YYYY-MM-DD
       birthdayctl calendar add --date YYYY-MM-DD --title TEXT [--time HH:MM]
       birthdayctl calendar update --id ID --title TEXT [--time HH:MM]
       birthdayctl calendar delete --id ID
       birthdayctl art trim FILE";

fn flag<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    let at = args.iter().position(|a| a == name)?;
    args.get(at + 1).map(String::as_str)
}

fn need<'a>(args: &'a [String], name: &str) -> Result<&'a str> {
    flag(args, name).ok_or_else(|| format!("{name} is required").into())
}

fn listed(events: Vec<Event>) -> Value {
    let events: Vec<_> = events
        .into_iter()
        .map(|e| json!({"id": e.id, "date": e.date, "time": e.time, "title": e.title}))
        .collect();
    json!({ "events": events })
}

fn calendar(verb: &str, args: &[String]) -> Result<Option<Value>> {
    let path = calendar::default_path();
    let store = Calendar::open(&path)?;
    let time = flag(args, "--time").unwrap_or("");
    Ok(Some(match verb {
        "init" => json!({"db": path, "ok": true}),
        "list-today" => listed(store.today()?),
        "list-range" => listed(store.range(need(args, "--start")?, need(args, "--end")?)?),
        "add" => {
            let id = store.add(need(args, "--date")?, time, need(args, "--title")?)?;
            json!({"id": id, "ok": true})
        }
        "update" => {
            let n = store.update(need(args, "--id")?, need(args, "--title")?, time)?;
            json!({"updated": n, "ok": n > 0})
        }
        "delete" => {
            let n = store.delete(need(args, "--id")?)?;
            json!({"deleted": n, "ok": n > 0})
        }
        "notify" => {
            calendar::notify(&store, &calendar::fired_path(), None, calendar::send)?;
            return Ok(None);
        }
        _ => return Err(USAGE.into()),
    }))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    match words[..] {
        ["calendar", verb, ..] => match calendar(verb, &args[2..]) {
            Ok(Some(answer)) => println!("{answer}"),
            Ok(None) => {}
            // The calendar window reads the reason from the first line of stderr.
            Err(error) => {
                eprintln!("{}", json!({"error": error.to_string(), "ok": false}));
                return ExitCode::FAILURE;
            }
        },
        // Art it cannot read or write stays as it came: the cover still shows, with its bars.
        ["art", "trim", file] => {
            if let Err(error) = art::trim(Path::new(file)) {
                eprintln!("art: {error}");
            }
        }
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    }
    ExitCode::SUCCESS
}
