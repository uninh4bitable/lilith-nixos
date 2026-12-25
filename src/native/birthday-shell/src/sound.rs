//! Volume, by way of birthday-audio. It runs only while the panel is open.
use crate::host::{Host, Job};
use serde_json::Value;
use std::process::Command;

/// `birthday-shell volume up|down`, for the keys: by the step of the settings, not over the most
/// they allow, and with the sound on.
pub fn step(up: bool) -> crate::Result<()> {
    let set = crate::theme::settings();
    let number = |key: &str, or: f64, least, most| {
        let v = set["volume"][key].as_f64().unwrap_or(or).round();
        (v as i32).clamp(least, most)
    };
    let pactl = |args: &[&str]| Command::new("pactl").env("LC_ALL", "C").args(args).output();
    let mut by = number("step", 2.0, 1, 10);
    if up {
        let said = pactl(&["get-sink-volume", "@DEFAULT_SINK@"])?.stdout;
        by = by.min(number("max", 100.0, 100, 150) - loudest(&String::from_utf8_lossy(&said)));
    }
    if by > 0 {
        // By so much and not to so much: the balance between the channels stays.
        let by = format!("{}{by}%", if up { '+' } else { '-' });
        pactl(&["set-sink-volume", "@DEFAULT_SINK@", &by])?;
    }
    pactl(&["set-sink-mute", "@DEFAULT_SINK@", "0"])?;
    Ok(())
}

fn loudest(said: &str) -> i32 {
    said.split_whitespace()
        .filter_map(|w| w.strip_suffix('%')?.parse().ok())
        .max()
        .unwrap_or(0)
}

#[test]
fn channels() {
    let said =
        "Volume: front-left: 26214 /  40% / -23.88 dB,   front-right: 32768 /  50% / -18.06 dB";
    assert_eq!((loudest(said), loudest("")), (50, 0));
}

#[derive(Default, Clone)]
pub struct Device {
    pub name: String,
    pub said: String,
    pub level: u32,
    pub mute: bool,
}

#[derive(Default)]
pub struct Sound {
    pub outs: Vec<Device>,
    pub ins: Vec<Device>,
    pub out: Option<usize>,
    pub mic: Option<usize>,
    wants: Vec<String>,
}

impl Sound {
    pub fn listen(&mut self, host: &mut Host) {
        host.run(
            Job::Sound,
            Command::new("birthday-audio").arg(std::process::id().to_string()),
        );
    }

    pub fn ask(&mut self, request: &str) {
        self.wants.push(format!("{request}\n"));
    }

    pub fn send(&mut self, host: &mut Host) {
        for want in self.wants.drain(..) {
            host.tell(Job::Sound, &want);
        }
    }

    pub fn hear(&mut self, line: &str) {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            return;
        };
        let list = |key: &str| -> Vec<Device> {
            v[key]
                .as_array()
                .into_iter()
                .flatten()
                .map(|d| Device {
                    name: d["name"].as_str().unwrap_or_default().into(),
                    said: d["description"].as_str().unwrap_or_default().into(),
                    level: d["volume"].as_u64().unwrap_or(0) as u32,
                    mute: d["mute"] == true,
                })
                .filter(|d| !d.name.ends_with(".monitor"))
                .collect()
        };
        (self.outs, self.ins) = (list("sinks"), list("sources"));
        self.out = self.outs.iter().position(|d| v["sink"] == d.name.as_str());
        self.mic = self.ins.iter().position(|d| v["source"] == d.name.as_str());
    }
}
