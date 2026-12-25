//! Desired state + clock + Game Mode → what the screen should show. Pure functions, so every
//! composition rule is unit-tested without a compositor.

use crate::color::{self, HwParams, NEUTRAL_K, ShaderParams};
use crate::config::{self, NightMode, Override, ProfileId, Settings};
use crate::schedule;

/// Adaptive's evening white point: a hint of warmth, well short of Night Light.
pub const ADAPTIVE_EVENING_K: f64 = 5700.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Off,
    Day,
    Warming,
    Night,
    Cooling,
    On,
    /// Auto mode, held on or off by the user until the next scheduled change.
    HeldOn,
    HeldOff,
}

impl Phase {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Day => "day",
            Self::Warming => "warming",
            Self::Night => "night",
            Self::Cooling => "cooling",
            Self::On => "on",
            Self::HeldOn => "held-on",
            Self::HeldOff => "held-off",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct NightStatus {
    pub phase: Phase,
    /// 0–1 share of the Night Light warmth applied now.
    pub level: f64,
    /// Night Light's own white point now (6500 K when inactive).
    pub mired: f64,
    /// Its white point at full strength (from the intensity).
    pub full_mired: f64,
    /// Next scheduled switch: (epoch, turns on). Auto mode only.
    pub next_change: Option<(i64, bool)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub night: NightStatus,
    /// Profile actually shown (Game Mode may swap in Gaming).
    pub profile: ProfileId,
    pub profile_mired: f64,
    /// Target for the hardware CTM.
    pub hw: HwParams,
    /// Effects only a screen shader can do; None when neutral or paused.
    pub shader: Option<ShaderParams>,
    /// The profile wants shader effects but Game Mode has paused them.
    pub shader_paused: bool,
    /// Something is easing continuously (a schedule or Adaptive ramp).
    pub ramping: bool,
    /// Next wall-clock instant at which the plan changes shape.
    pub next_wake: Option<i64>,
}

pub struct Inputs {
    pub now: i64,
    pub game_mode: bool,
}

/// Clears an override whose time has come. Returns true when the settings changed.
pub fn expire_override(s: &mut Settings, now: i64) -> bool {
    let nl = &mut s.night_light;
    if nl.override_kind != Override::None && now >= nl.override_until {
        nl.override_kind = Override::None;
        nl.override_until = 0;
        return true;
    }
    false
}

pub fn night_status(s: &Settings, now: i64) -> NightStatus {
    let nl = &s.night_light;
    let neutral = color::mired(NEUTRAL_K);
    let full = s.night_mired();
    let sched = s.schedule();
    let minute = schedule::minute_of_day(now);
    let (phase, level, next_change) = match nl.mode {
        NightMode::Off => (Phase::Off, 0.0, None),
        NightMode::On => (Phase::On, 1.0, None),
        NightMode::Auto => {
            let next = next_switch(&sched, now);
            match nl.override_kind {
                Override::On if now < nl.override_until => (Phase::HeldOn, 1.0, next),
                Override::Off if now < nl.override_until => (Phase::HeldOff, 0.0, next),
                _ => {
                    let level = sched.level_at(minute);
                    let night = sched.is_night(minute);
                    let phase = if level >= 1.0 {
                        Phase::Night
                    } else if level <= 0.0 {
                        Phase::Day
                    } else if night {
                        Phase::Warming
                    } else {
                        Phase::Cooling
                    };
                    (phase, level, next)
                }
            }
        }
    };
    NightStatus {
        phase,
        level,
        mired: neutral + (full - neutral) * level,
        full_mired: full,
        next_change,
    }
}

/// Next scheduled start or end after `now`, and whether it turns Night Light on.
pub fn next_switch(sched: &schedule::Schedule, now: i64) -> Option<(i64, bool)> {
    let on = schedule::next_wall_time(now, &[f64::from(sched.start)])?;
    let off = schedule::next_wall_time(now, &[f64::from(sched.end)])?;
    Some(if on <= off { (on, true) } else { (off, false) })
}

pub fn plan(s: &Settings, inputs: &Inputs) -> Plan {
    let night = night_status(s, inputs.now);
    let profile = if inputs.game_mode && s.game_mode.gaming_profile {
        ProfileId::Gaming
    } else {
        s.profile
    };
    let params = config::preset(profile, &s.custom);
    let sched = s.schedule();
    let minute = schedule::minute_of_day(inputs.now);

    let neutral = color::mired(NEUTRAL_K);
    let profile_mired = if profile == ProfileId::Adaptive {
        sched.adaptive_mired(minute, neutral, color::mired(ADAPTIVE_EVENING_K))
    } else {
        color::mired(params.temperature)
    };

    // One white point, not two stacked tints: whichever of the profile and Night Light is
    // warmer wins, so a warm profile never doubles Night Light's warmth.
    let mut hw = params.hardware();
    hw.mired = profile_mired.max(night.mired);

    let wanted = params.shader();
    let (shader, shader_paused) = if wanted.is_neutral() {
        (None, false)
    } else if inputs.game_mode && s.game_mode.pause_shader {
        (None, true)
    } else {
        (Some(wanted), false)
    };

    let night_ramp = night.level > 0.0 && night.level < 1.0;
    let adaptive_ramp = profile == ProfileId::Adaptive
        && profile_mired > neutral + 1e-6
        && profile_mired < color::mired(ADAPTIVE_EVENING_K) - 1e-6;

    let mut breakpoints: Vec<f64> = Vec::with_capacity(8);
    let auto_free =
        s.night_light.mode == NightMode::Auto && s.night_light.override_kind == Override::None;
    if auto_free {
        breakpoints.extend(sched.breakpoints());
    }
    if profile == ProfileId::Adaptive {
        breakpoints.extend(sched.adaptive_breakpoints());
    }
    let mut next_wake = schedule::next_wall_time(inputs.now, &breakpoints);
    if s.night_light.override_kind != Override::None {
        let until = s.night_light.override_until;
        next_wake = Some(next_wake.map_or(until, |w| w.min(until)));
    }

    Plan {
        night,
        profile,
        profile_mired,
        hw,
        shader,
        shader_paused,
        ramping: night_ramp || adaptive_ramp,
        next_wake,
    }
}

/// While ramping: the first instant (to the second) when the quantized CTM differs from now.
/// Commits only happen when the screen would actually change.
pub fn next_visible_change(s: &Settings, inputs: &Inputs, limit: i64) -> i64 {
    let at = |t: i64| {
        color::quantize(&color::ctm(
            plan(
                s,
                &Inputs {
                    now: t,
                    game_mode: inputs.game_mode,
                },
            )
            .hw,
        ))
    };
    let current = at(inputs.now);
    let mut step = 1;
    let mut t = inputs.now + 1;
    while t < limit {
        if at(t) != current {
            return t;
        }
        // A level change of one 1/256 step takes many seconds: widen the stride as we go.
        step = (step * 2).min(15);
        t += step;
    }
    limit
}

/// What a quick toggle means in each mode: flips On/Off; in Auto holds the opposite of the
/// schedule until its next change, or releases an existing hold.
pub fn toggle(s: &mut Settings, now: i64) {
    let nl = &mut s.night_light;
    match nl.mode {
        NightMode::Off => nl.mode = NightMode::On,
        NightMode::On => nl.mode = NightMode::Off,
        NightMode::Auto => {
            if nl.override_kind != Override::None {
                nl.override_kind = Override::None;
                nl.override_until = 0;
                return;
            }
            hold(s, now, None);
        }
    }
}

/// Holds Auto mode on or off until the next scheduled switch. `state` None: opposite of now.
pub fn hold(s: &mut Settings, now: i64, state: Option<bool>) {
    let sched = s.schedule();
    let lit = sched.level_at(schedule::minute_of_day(now)) >= 0.5;
    let want_on = state.unwrap_or(!lit);
    let nl = &mut s.night_light;
    nl.mode = NightMode::Auto;
    if want_on == lit {
        nl.override_kind = Override::None;
        nl.override_until = 0;
        return;
    }
    nl.override_kind = if want_on { Override::On } else { Override::Off };
    // Until the schedule itself would make the same switch.
    nl.override_until = next_switch(&sched, now).map_or(now + 12 * 3600, |(t, _)| t);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{GameModePolicy, Params};

    fn settings_at(mode: NightMode) -> Settings {
        let mut s = Settings::default();
        s.night_light.mode = mode;
        s.night_light.transition_minutes = 0;
        s
    }

    /// An epoch whose local wall time is `hh:mm` (today in the test's zone).
    fn at(hh: u32, mm: u32) -> i64 {
        schedule::init_timezone();
        schedule::local_epoch(1_796_900_000, 0, f64::from(hh * 60 + mm))
    }

    #[test]
    fn modes_drive_the_level() {
        let off = plan(
            &settings_at(NightMode::Off),
            &Inputs {
                now: at(23, 0),
                game_mode: false,
            },
        );
        assert_eq!(off.night.level, 0.0);
        assert!(color::is_identity(&color::quantize(&color::ctm(off.hw))));
        let on = plan(
            &settings_at(NightMode::On),
            &Inputs {
                now: at(12, 0),
                game_mode: false,
            },
        );
        assert_eq!(on.night.level, 1.0);
        let auto_night = plan(
            &settings_at(NightMode::Auto),
            &Inputs {
                now: at(23, 0),
                game_mode: false,
            },
        );
        assert_eq!(auto_night.night.phase, Phase::Night);
        let auto_day = plan(
            &settings_at(NightMode::Auto),
            &Inputs {
                now: at(12, 0),
                game_mode: false,
            },
        );
        assert_eq!(auto_day.night.phase, Phase::Day);
        assert_eq!(auto_day.night.next_change.map(|c| c.1), Some(true));
    }

    #[test]
    fn warmer_white_point_wins_without_stacking() {
        let mut s = settings_at(NightMode::On);
        s.profile = ProfileId::Cinema;
        let p = plan(
            &s,
            &Inputs {
                now: at(12, 0),
                game_mode: false,
            },
        );
        assert_eq!(p.hw.mired, p.night.mired.max(p.profile_mired));
        assert!(
            (p.hw.mired - p.night.mired).abs() < 1e-9,
            "night light is warmer than cinema"
        );
        s.night_light.mode = NightMode::Off;
        let p = plan(
            &s,
            &Inputs {
                now: at(12, 0),
                game_mode: false,
            },
        );
        assert!((color::kelvin(p.hw.mired) - 6100.0).abs() < 1.0);
    }

    #[test]
    fn shader_only_for_what_the_ctm_cannot_do() {
        let mut s = settings_at(NightMode::Off);
        for (id, needs) in [
            (ProfileId::Natural, false),
            (ProfileId::Adaptive, false),
            (ProfileId::Vivid, true),
            (ProfileId::Cinema, true),
            (ProfileId::Gaming, true),
        ] {
            s.profile = id;
            let p = plan(
                &s,
                &Inputs {
                    now: at(12, 0),
                    game_mode: false,
                },
            );
            assert_eq!(p.shader.is_some(), needs, "{id:?}");
            assert!(p.hw.saturation <= 1.0);
        }
        s.profile = ProfileId::Custom;
        s.custom = Params {
            saturation: 0.7,
            ..Params::default()
        };
        let p = plan(
            &s,
            &Inputs {
                now: at(12, 0),
                game_mode: false,
            },
        );
        assert!(p.shader.is_none() && (p.hw.saturation - 0.7).abs() < 1e-9);
    }

    #[test]
    fn game_mode_policies() {
        let mut s = settings_at(NightMode::On);
        s.profile = ProfileId::Vivid;
        s.game_mode = GameModePolicy {
            pause_shader: true,
            gaming_profile: false,
        };
        let p = plan(
            &s,
            &Inputs {
                now: at(12, 0),
                game_mode: true,
            },
        );
        assert!(p.shader.is_none() && p.shader_paused);
        assert_eq!(
            p.night.level, 1.0,
            "Night Light is hardware and keeps working"
        );
        s.game_mode = GameModePolicy {
            pause_shader: false,
            gaming_profile: true,
        };
        let p = plan(
            &s,
            &Inputs {
                now: at(12, 0),
                game_mode: true,
            },
        );
        assert_eq!(p.profile, ProfileId::Gaming);
        assert!(p.shader.is_some());
        let p = plan(
            &s,
            &Inputs {
                now: at(12, 0),
                game_mode: false,
            },
        );
        assert_eq!(
            p.profile,
            ProfileId::Vivid,
            "the chosen profile returns after Game Mode"
        );
    }

    #[test]
    fn toggle_in_auto_holds_until_next_switch() {
        let mut s = settings_at(NightMode::Auto);
        let now = at(21, 0);
        toggle(&mut s, now);
        assert_eq!(s.night_light.override_kind, Override::Off);
        let until = s.night_light.override_until;
        assert_eq!(until, schedule::local_epoch(now, 1, 360.0));
        assert_eq!(
            plan(
                &s,
                &Inputs {
                    now,
                    game_mode: false
                }
            )
            .night
            .phase,
            Phase::HeldOff
        );
        assert!(!expire_override(&mut s, until - 1));
        assert!(expire_override(&mut s, until));
        assert_eq!(s.night_light.override_kind, Override::None);
        // Toggling again releases the hold.
        toggle(&mut s, now);
        toggle(&mut s, now);
        assert_eq!(s.night_light.override_kind, Override::None);
    }

    #[test]
    fn plan_wakes_at_the_next_breakpoint() {
        let s = settings_at(NightMode::Auto);
        let now = at(12, 0);
        let p = plan(
            &s,
            &Inputs {
                now,
                game_mode: false,
            },
        );
        assert_eq!(p.next_wake, Some(at(19, 0)));
        assert!(!p.ramping);
    }

    #[test]
    fn ramps_report_their_next_visible_step() {
        let mut s = settings_at(NightMode::Auto);
        s.night_light.transition_minutes = 30;
        s.night_light.intensity = 1.0;
        let now = at(19, 10);
        let p = plan(
            &s,
            &Inputs {
                now,
                game_mode: false,
            },
        );
        assert!(p.ramping && p.night.phase == Phase::Warming);
        let next = next_visible_change(
            &s,
            &Inputs {
                now,
                game_mode: false,
            },
            now + 600,
        );
        assert!(next > now && next < now + 60, "{}", next - now);
    }
}
