use crate::{Action, Result};
use std::path::Path;
use wayland_client::{
    Connection, Dispatch, QueueHandle, delegate_noop,
    globals::{GlobalList, GlobalListContents},
    protocol::{wl_registry, wl_seat::WlSeat},
};
use wayland_protocols::ext::idle_notify::v1::client::{
    ext_idle_notification_v1::{Event, ExtIdleNotificationV1},
    ext_idle_notifier_v1::ExtIdleNotifierV1,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timers([u32; 3]);
impl Default for Timers {
    fn default() -> Self {
        Self([10, 30, 0])
    }
}
impl Timers {
    pub fn load(path: &Path) -> Result<Self> {
        Self::parse(&std::fs::read(path)?)
    }
    fn parse(bytes: &[u8]) -> Result<Self> {
        let data: serde_json::Value = serde_json::from_slice(bytes)?;
        if !data.is_object()
            || ["idle", "lockTimer"]
                .iter()
                .any(|k| data.get(k).is_some_and(|v| !v.is_object()))
        {
            return Err("invalid settings".into());
        }
        let mut times = Self::default();
        for (index, key) in [
            "/lockTimer/minutes",
            "/idle/suspendMinutes",
            "/idle/dpmsMinutes",
        ]
        .iter()
        .enumerate()
        {
            if let Some(value) = data.pointer(key) {
                let n = value.as_u64().ok_or("invalid idle timeout")?;
                if n > u64::from(u32::MAX / 60_000) || (index == 0 && n == 0) {
                    return Err("idle timeout out of range".into());
                }
                times.0[index] = n as u32;
            }
        }
        Ok(times)
    }
}

pub struct Idle {
    manager: ExtIdleNotifierV1,
    seat: WlSeat,
    handle: QueueHandle<Self>,
    timers: Timers,
    minute_ms: u32,
    listeners: Vec<ExtIdleNotificationV1>,
    screen_off: bool,
    pub actions: Vec<Action>,
}

impl Idle {
    pub fn new(
        globals: &GlobalList,
        handle: QueueHandle<Self>,
        timers: Timers,
        minute_ms: u32,
    ) -> Result<Self> {
        let mut idle = Self {
            manager: globals.bind(&handle, 1..=1, ())?,
            seat: globals.bind(&handle, 1..=1, ())?,
            handle,
            timers,
            minute_ms,
            listeners: vec![],
            screen_off: false,
            actions: vec![],
        };
        idle.reset();
        Ok(idle)
    }
    pub fn update(&mut self, timers: Timers) {
        if timers != self.timers {
            self.timers = timers;
            self.reset();
        }
    }
    pub fn reset(&mut self) {
        if std::mem::take(&mut self.screen_off) {
            self.actions.push(Action::On);
        }
        for l in self.listeners.drain(..) {
            l.destroy();
        }
        for (minutes, action) in
            self.timers
                .0
                .into_iter()
                .zip([Action::Lock, Action::Sleep, Action::Off])
        {
            if minutes > 0 {
                // Standard notifications honour Caffeine and application inhibitors.
                self.listeners.push(self.manager.get_idle_notification(
                    minutes * self.minute_ms,
                    &self.seat,
                    &self.handle,
                    action,
                ));
            }
        }
    }
}

impl Dispatch<ExtIdleNotificationV1, Action> for Idle {
    fn event(
        state: &mut Self,
        source: &ExtIdleNotificationV1,
        event: Event,
        action: &Action,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if !state.listeners.contains(source) {
            return;
        }
        match event {
            Event::Idled => {
                if *action == Action::Off {
                    state.screen_off = true;
                }
                state.actions.push(*action);
            }
            Event::Resumed if *action == Action::Off => {
                state.screen_off = false;
                state.actions.push(Action::On);
            }
            _ => {}
        }
    }
}
impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Idle {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
delegate_noop!(Idle: ignore WlSeat);
delegate_noop!(Idle: ignore ExtIdleNotifierV1);

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn defaults_and_disabled_timers() {
        assert_eq!(Timers::parse(b"{}").unwrap(), Timers::default());
        assert_eq!(
            Timers::parse(
                br#"{"lockTimer":{"minutes":7},"idle":{"suspendMinutes":0,"dpmsMinutes":4}}"#
            )
            .unwrap()
            .0,
            [7, 0, 4]
        );
    }
    #[test]
    fn reject_invalid_timeout_or_partial_file() {
        for json in [
            r#"{"lockTimer":{"minutes":0}}"#,
            r#"{"idle":{"dpmsMinutes":-1}}"#,
            r#"{"idle":{"suspendMinutes":1000000}}"#,
            "{",
            r#"{"idle":null}"#,
            "null",
        ] {
            assert!(Timers::parse(json.as_bytes()).is_err());
        }
    }
}
