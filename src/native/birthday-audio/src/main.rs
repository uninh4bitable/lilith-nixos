//! One libpulse connection for the lifetime of the shell's audio manager. Use
//! the Pulse view of PipeWire for port names, monitors and virtual sources.
//! The same main loop watches stdin. No server, worker thread or polling.
use libpulse_binding::{
    callbacks::ListResult,
    context::{Context, FlagSet, State, subscribe::InterestMaskSet as Mask},
    mainloop::{
        api::Mainloop as _,
        events::io::FlagSet as Io,
        standard::{IterateResult, Mainloop},
    },
    operation,
    volume::{ChannelVolumes, Volume},
};
use rustix::process::{Signal, getppid, set_parent_process_death_signal};
use serde::{Deserialize, Serialize};
use std::{
    cell::{Cell, RefCell},
    io,
    rc::Rc,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Default, Serialize, PartialEq)]
struct Snapshot {
    sink: String,
    source: String,
    sinks: Vec<Device>,
    sources: Vec<Device>,
}

#[derive(Serialize, PartialEq)]
struct Device {
    name: String,
    description: String,
    volume: Option<u32>,
    mute: bool,
    active_port: String,
}

fn percent(volume: &ChannelVolumes) -> Option<u32> {
    // pactl reports the first channel rounded to the nearest percent.
    volume
        .get()
        .first()
        .map(|v| ((u64::from(v.0) * 100 + 32768) / 65536) as u32)
}

fn dispatch(ml: &mut Mainloop, ctx: &Context) -> Result<()> {
    if !matches!(ml.iterate(true), IterateResult::Success(_)) || !ctx.get_state().is_good() {
        return Err("audio connection closed".into());
    }
    Ok(())
}

fn snapshot(ml: &mut Mainloop, ctx: &Context) -> Result<Snapshot> {
    let info = ctx.introspect();
    let state = Rc::new(RefCell::new(Snapshot::default()));
    let data = state.clone();
    let server = info.get_server_info(move |s| {
        let mut d = data.borrow_mut();
        d.sink = s.default_sink_name.as_deref().unwrap_or_default().into();
        d.source = s.default_source_name.as_deref().unwrap_or_default().into();
    });
    let data = state.clone();
    let sinks = info.get_sink_info_list(move |result| {
        if let ListResult::Item(s) = result {
            data.borrow_mut().sinks.push(Device {
                name: s.name.as_deref().unwrap_or_default().into(),
                description: s.description.as_deref().unwrap_or_default().into(),
                volume: percent(&s.volume),
                mute: s.mute,
                active_port: s
                    .active_port
                    .as_ref()
                    .and_then(|p| p.name.as_deref())
                    .unwrap_or_default()
                    .into(),
            });
        }
    });
    let data = state.clone();
    let sources = info.get_source_info_list(move |result| {
        if let ListResult::Item(s) = result {
            data.borrow_mut().sources.push(Device {
                name: s.name.as_deref().unwrap_or_default().into(),
                description: s.description.as_deref().unwrap_or_default().into(),
                volume: percent(&s.volume),
                mute: s.mute,
                active_port: String::new(),
            });
        }
    });
    while [server.get_state(), sinks.get_state(), sources.get_state()]
        .contains(&operation::State::Running)
    {
        dispatch(ml, ctx)?;
    }
    Ok(state.take())
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Request {
    Volume(u16),
    MicVolume(u16),
    ToggleMute,
    ToggleMicMute,
    Mute(bool),
    MicMute(bool),
    Sink(String),
    Source(String),
    Refresh,
}

fn level(pct: u16) -> ChannelVolumes {
    let mut v = ChannelVolumes::default();
    v.set(1, Volume(Volume::NORMAL.0 * u32::from(pct.min(1000)) / 100));
    v
}

fn apply(ml: &mut Mainloop, ctx: &mut Context, request: Request) -> Result<()> {
    let mut info = ctx.introspect();
    let write = match request {
        Request::Volume(v) => info.set_sink_volume_by_name("@DEFAULT_SINK@", &level(v), None),
        Request::MicVolume(v) => {
            info.set_source_volume_by_name("@DEFAULT_SOURCE@", &level(v), None)
        }
        Request::ToggleMute | Request::ToggleMicMute => {
            // Serialize read/modify/write on the server connection. A cached
            // boolean can belong to another device or predate a previous toggle.
            let state = snapshot(ml, ctx)?;
            if matches!(request, Request::ToggleMute) {
                if let Some(s) = state.sinks.iter().find(|d| d.name == state.sink) {
                    info.set_sink_mute_by_name(&s.name, !s.mute, None)
                } else {
                    return Ok(());
                }
            } else if let Some(s) = state.sources.iter().find(|d| d.name == state.source) {
                info.set_source_mute_by_name(&s.name, !s.mute, None)
            } else {
                return Ok(());
            }
        }
        Request::Mute(m) => info.set_sink_mute_by_name("@DEFAULT_SINK@", m, None),
        Request::MicMute(m) => info.set_source_mute_by_name("@DEFAULT_SOURCE@", m, None),
        Request::Sink(name) if !name.contains('\0') => ctx.set_default_sink(&name, |_| {}),
        Request::Source(name) if !name.contains('\0') => ctx.set_default_source(&name, |_| {}),
        _ => return Ok(()),
    };
    // PipeWire-Pulse can acknowledge the command after a subsequent list
    // request has already completed. Do not read back or apply another
    // command until the server has acknowledged this one.
    while write.get_state() == operation::State::Running {
        dispatch(ml, ctx)?;
    }
    Ok(())
}

fn main() -> Result<()> {
    // Cover owner loss even while libpulse is waiting for a server reply.
    let owner: i32 = std::env::args()
        .nth(1)
        .ok_or("expected shell PID")?
        .parse()?;
    set_parent_process_death_signal(Some(Signal::KILL))?;
    if getppid().map(|p| p.as_raw_pid()) != Some(owner) {
        return Err("shell parent lost".into());
    }
    let mut ml = Mainloop::new().ok_or("audio mainloop")?;
    let mut ctx = Context::new(&ml, "birthday-audio").ok_or("audio context")?;
    let input = Rc::new(Cell::new(false));
    let wake = input.clone();
    let mut stdin = ml
        .new_io_event(
            0,
            Io::INPUT,
            Box::new(move |mut event, _, _| {
                // The loop may still be dispatching a libpulse reply. Do not spin
                // on a readable pipe until the outer loop can drain it.
                event.enable(Io::NULL);
                wake.set(true);
            }),
        )
        .ok_or("audio control pipe")?;
    ctx.connect(None, FlagSet::NOAUTOSPAWN, None)?;
    while ctx.get_state() != State::Ready {
        dispatch(&mut ml, &ctx)?;
    }

    let changed = Rc::new(Cell::new(true));
    let dirty = changed.clone();
    ctx.set_subscribe_callback(Some(Box::new(move |_, _, _| dirty.set(true))));
    let subscribed = Rc::new(Cell::new(false));
    let ok = subscribed.clone();
    let op = ctx.subscribe(
        Mask::SINK | Mask::SOURCE | Mask::SERVER | Mask::CARD,
        move |success| ok.set(success),
    );
    while op.get_state() == operation::State::Running {
        dispatch(&mut ml, &ctx)?;
    }
    if !subscribed.get() {
        return Err("subscription refused".into());
    }

    let mut last = None;
    let mut pending = Vec::new();
    let mut buf = [0u8; 4096];
    loop {
        if input.replace(false) {
            let n = rustix::io::read(io::stdin(), &mut buf)?;
            if n == 0 {
                return Ok(());
            }
            stdin.enable(Io::INPUT);
            pending.extend_from_slice(&buf[..n]);
            while let Some(end) = pending.iter().position(|b| *b == b'\n') {
                if let Ok(request) = serde_json::from_slice(&pending[..end]) {
                    apply(&mut ml, &mut ctx, request)?;
                    changed.set(true);
                }
                pending.drain(..=end);
            }
            if pending.len() > 65536 {
                return Err("oversized command".into());
            }
        }
        // Events arriving during any of the three replies earn just one more snapshot.
        if changed.replace(false) {
            let next = snapshot(&mut ml, &ctx)?;
            if last.as_ref() != Some(&next) {
                println!("{}", serde_json::to_string(&next)?);
                last = Some(next);
            }
        } else {
            dispatch(&mut ml, &ctx)?;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_channel_and_amplification() {
        assert_eq!(percent(&ChannelVolumes::default()), None);
        for pct in [0, 1, 42, 99, 100, 125, 150] {
            let mut v = level(pct);
            v.set_len(2);
            v.get_mut()[1] = Volume::MUTED;
            assert_eq!(percent(&v), Some(pct.into()));
        }
    }
}
