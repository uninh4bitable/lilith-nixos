//! Wall-clock schedule maths. Local time goes through libc so DST and the system zone database
//! behave exactly as everywhere else on the machine.

use std::sync::atomic::{AtomicBool, Ordering};

pub const DAY: f64 = 1440.0;

/// Minutes since local midnight, with the seconds as a fraction.
pub fn minute_of_day(epoch: i64) -> f64 {
    let tm = local_tm(epoch);
    f64::from(tm.tm_hour) * 60.0 + f64::from(tm.tm_min) + f64::from(tm.tm_sec) / 60.0
}

fn local_tm(epoch: i64) -> libc::tm {
    // SAFETY: localtime_r only writes the tm we hand it; a zeroed tm is a valid value.
    unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        let t = epoch as libc::time_t;
        libc::localtime_r(&t, &mut tm);
        tm
    }
}

/// Epoch of `minute` (local wall clock) on the local date of `epoch` shifted by `days`.
/// mktime resolves DST: a wall time skipped by a spring-forward lands just after the gap.
pub fn local_epoch(epoch: i64, days: i32, minute: f64) -> i64 {
    let mut tm = local_tm(epoch);
    let whole = minute.floor() as i32;
    tm.tm_mday += days;
    tm.tm_hour = whole / 60;
    tm.tm_min = whole % 60;
    tm.tm_sec = ((minute - f64::from(whole)) * 60.0).round() as i32;
    tm.tm_isdst = -1;
    // SAFETY: tm is a valid, normalisable broken-down time.
    unsafe { libc::mktime(&mut tm) as i64 }
}

unsafe extern "C" {
    // POSIX, in every libc; the libc crate does not bind it.
    fn tzset();
}

static TZ_FROM_ENV: AtomicBool = AtomicBool::new(false);
static TZ_TOGGLE: AtomicBool = AtomicBool::new(false);

/// Call once at start-up, before any other thread exists.
pub fn init_timezone() {
    TZ_FROM_ENV.store(std::env::var_os("TZ").is_some(), Ordering::Relaxed);
    reload_timezone();
}

/// Re-read /etc/localtime after a timezone change. glibc re-reads the zone only when TZ
/// changes, so TZ alternates between two spellings of the same file. An explicit TZ from the
/// environment is the user's choice and is left alone.
pub fn reload_timezone() {
    if TZ_FROM_ENV.load(Ordering::Relaxed) {
        // SAFETY: tzset has no preconditions.
        unsafe { tzset() };
        return;
    }
    let flip = !TZ_TOGGLE.fetch_xor(true, Ordering::Relaxed);
    let value: &std::ffi::CStr = if flip {
        c":/etc/localtime"
    } else {
        c"/etc/localtime"
    };
    // SAFETY: the daemon is single-threaded, so nothing reads the environment concurrently.
    unsafe {
        libc::setenv(c"TZ".as_ptr(), value.as_ptr(), 1);
        tzset();
    }
}

/// "HH:MM" ⇄ minutes since midnight.
pub fn parse_hhmm(s: &str) -> Option<u32> {
    let (h, m) = s.trim().split_once(':')?;
    let m = m.split(':').next()?; // tolerate HH:MM:SS
    let (h, m): (u32, u32) = (h.trim().parse().ok()?, m.trim().parse().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

pub fn format_hhmm(minute: u32) -> String {
    format!("{:02}:{:02}", (minute / 60) % 24, minute % 60)
}

fn smooth(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Night from `start` to `end` (minutes of day; may cross midnight), easing in over
/// `transition` minutes after `start` and out over `transition` minutes after `end`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Schedule {
    pub start: u32,
    pub end: u32,
    pub transition: u32,
}

impl Schedule {
    fn night_len(&self) -> f64 {
        f64::from((self.end + 1440 - self.start) % 1440)
    }

    /// Never longer than half the night or half the day, so a ramp always finishes.
    fn ramp(&self) -> f64 {
        let night = self.night_len();
        f64::from(self.transition)
            .min(night / 2.0)
            .min((DAY - night) / 2.0)
            .max(0.0)
    }

    /// 0 by day, 1 by night, eased in between.
    pub fn level_at(&self, minute: f64) -> f64 {
        let night = self.night_len();
        if night <= 0.0 {
            return 0.0;
        }
        let ramp = self.ramp();
        let since_start = (minute - f64::from(self.start)).rem_euclid(DAY);
        if since_start < night {
            if ramp <= 0.0 {
                1.0
            } else {
                smooth(since_start / ramp)
            }
        } else {
            let since_end = since_start - night;
            if ramp <= 0.0 {
                0.0
            } else {
                1.0 - smooth(since_end / ramp)
            }
        }
    }

    /// True from `start` to `end`: the scheduled night, regardless of the fade.
    pub fn is_night(&self, minute: f64) -> bool {
        (minute - f64::from(self.start)).rem_euclid(DAY) < self.night_len()
    }

    /// Minutes of day where the level stops or starts moving.
    pub fn breakpoints(&self) -> [f64; 4] {
        let r = self.ramp();
        let (s, e) = (f64::from(self.start), f64::from(self.end));
        [s, (s + r).rem_euclid(DAY), e, (e + r).rem_euclid(DAY)]
    }

    /// Adaptive profile white point: neutral by day, `eve_mired` through the night, easing over
    /// up to two hours before the night starts and after it ends.
    pub fn adaptive_mired(&self, minute: f64, day_mired: f64, eve_mired: f64) -> f64 {
        let night = self.night_len();
        let day = DAY - night;
        let lead = 120.0_f64.min(day / 2.0);
        let since_start = (minute - f64::from(self.start)).rem_euclid(DAY);
        if since_start < night || lead <= 0.0 {
            return eve_mired;
        }
        let since_end = since_start - night;
        let until_start = day - since_end;
        let t = if since_end < lead {
            1.0 - smooth(since_end / lead)
        } else if until_start < lead {
            smooth(1.0 - until_start / lead)
        } else {
            0.0
        };
        day_mired + (eve_mired - day_mired) * t
    }

    pub fn adaptive_breakpoints(&self) -> [f64; 4] {
        let night = self.night_len();
        let lead = 120.0_f64.min((DAY - night) / 2.0);
        let (s, e) = (f64::from(self.start), f64::from(self.end));
        [(s - lead).rem_euclid(DAY), s, e, (e + lead).rem_euclid(DAY)]
    }
}

/// The first epoch after `now` whose local wall time is one of `minutes`.
pub fn next_wall_time(now: i64, minutes: &[f64]) -> Option<i64> {
    let mut best: Option<i64> = None;
    for &m in minutes {
        // Three days covers a DST shift moving today's instance behind `now`.
        for day in 0..3 {
            let t = local_epoch(now, day, m);
            if t > now {
                best = Some(best.map_or(t, |b| b.min(t)));
                break;
            }
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sched(start: &str, end: &str, transition: u32) -> Schedule {
        Schedule {
            start: parse_hhmm(start).unwrap(),
            end: parse_hhmm(end).unwrap(),
            transition,
        }
    }

    #[test]
    fn hhmm_round_trip_and_rejects() {
        assert_eq!(parse_hhmm("19:00"), Some(1140));
        assert_eq!(parse_hhmm("06:00:00"), Some(360));
        assert_eq!(format_hhmm(1140), "19:00");
        for bad in ["24:00", "7", "12:60", "", "ab:cd"] {
            assert_eq!(parse_hhmm(bad), None, "{bad}");
        }
    }

    #[test]
    fn night_across_midnight() {
        let s = sched("19:00", "06:00", 0);
        assert_eq!(s.level_at(18.0 * 60.0), 0.0);
        assert_eq!(s.level_at(19.0 * 60.0), 1.0);
        assert_eq!(s.level_at(23.0 * 60.0 + 59.0), 1.0);
        assert_eq!(s.level_at(0.0), 1.0);
        assert_eq!(s.level_at(5.0 * 60.0 + 59.0), 1.0);
        assert_eq!(s.level_at(6.0 * 60.0), 0.0);
        assert!(s.is_night(2.0 * 60.0) && !s.is_night(12.0 * 60.0));
    }

    #[test]
    fn night_within_one_day() {
        let s = sched("01:00", "05:00", 0);
        assert_eq!(s.level_at(0.5 * 60.0), 0.0);
        assert_eq!(s.level_at(3.0 * 60.0), 1.0);
        assert_eq!(s.level_at(6.0 * 60.0), 0.0);
    }

    #[test]
    fn transitions_ease_and_are_continuous() {
        let s = sched("19:00", "06:00", 30);
        assert_eq!(s.level_at(1140.0), 0.0);
        assert!((s.level_at(1155.0) - 0.5).abs() < 1e-9);
        assert_eq!(s.level_at(1170.0), 1.0);
        assert_eq!(s.level_at(360.0), 1.0);
        assert!((s.level_at(375.0) - 0.5).abs() < 1e-9);
        assert_eq!(s.level_at(390.0), 0.0);
        // No jumps anywhere in the day.
        let mut last = s.level_at(0.0);
        let mut m = 0.0;
        while m < DAY {
            let v = s.level_at(m);
            assert!((v - last).abs() < 0.03, "{m}: {last} -> {v}");
            last = v;
            m += 0.25;
        }
    }

    #[test]
    fn ramp_never_outlasts_a_short_night() {
        let s = sched("23:00", "23:20", 60);
        assert!((s.level_at(23.0 * 60.0 + 10.0) - 1.0).abs() < 1e-9);
        assert_eq!(s.level_at(23.0 * 60.0 + 30.0), 0.0);
    }

    #[test]
    fn adaptive_is_neutral_by_day_and_warm_by_night() {
        let s = sched("19:00", "06:00", 20);
        let (day, eve) = (153.8, 175.4);
        assert_eq!(s.adaptive_mired(12.0 * 60.0, day, eve), day);
        assert_eq!(s.adaptive_mired(2.0 * 60.0, day, eve), eve);
        let mid = s.adaptive_mired(18.0 * 60.0, day, eve);
        assert!(mid > day && mid < eve);
    }

    #[test]
    fn next_wall_time_is_strictly_future() {
        init_timezone();
        let now = 1_796_900_000;
        let next = next_wall_time(now, &[0.0, 720.0]).unwrap();
        assert!(next > now && next - now <= 13 * 3600);
    }
}
