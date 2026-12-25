//! Desired state: what the user asked for, persisted as JSON beside the shell's settings.json.
//! The daemon is its only writer; the shell changes it through IPC.

use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::color::{self, MIN_K, NEUTRAL_K};
use crate::schedule::{self, Schedule};

pub const VERSION: u32 = 1;
/// 100 % intensity: warm amber with a trace of blue left.
pub const FULL_NIGHT_K: f64 = MIN_K;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NightMode {
    Off,
    #[default]
    Auto,
    On,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Override {
    #[default]
    None,
    On,
    Off,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProfileId {
    #[default]
    Natural,
    Adaptive,
    Vivid,
    Cinema,
    Gaming,
    Custom,
}

impl ProfileId {
    pub const ALL: [ProfileId; 6] = [
        Self::Natural,
        Self::Adaptive,
        Self::Vivid,
        Self::Cinema,
        Self::Gaming,
        Self::Custom,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Natural => "natural",
            Self::Adaptive => "adaptive",
            Self::Vivid => "vivid",
            Self::Cinema => "cinema",
            Self::Gaming => "gaming",
            Self::Custom => "custom",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct NightLight {
    pub mode: NightMode,
    /// 0–1, mapped evenly in mireds from 6500 K to FULL_NIGHT_K.
    pub intensity: f64,
    pub start: String,
    pub end: String,
    pub transition_minutes: u32,
    /// A temporary choice in Auto mode that lasts until the next scheduled change.
    #[serde(rename = "override")]
    pub override_kind: Override,
    pub override_until: i64,
}

impl Default for NightLight {
    fn default() -> Self {
        Self {
            mode: NightMode::Auto,
            intensity: 0.5,
            start: "19:00".into(),
            end: "06:00".into(),
            transition_minutes: 20,
            override_kind: Override::None,
            override_until: 0,
        }
    }
}

/// One profile's parameters. Each is neutral at its default.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Params {
    pub temperature: f64,
    pub saturation: f64,
    pub contrast: f64,
    pub gamma: f64,
    pub brightness: f64,
}

impl Default for Params {
    fn default() -> Self {
        Self {
            temperature: NEUTRAL_K,
            saturation: 1.0,
            contrast: 1.0,
            gamma: 1.0,
            brightness: 1.0,
        }
    }
}

impl Params {
    fn sanitized(self) -> Self {
        let d = Self::default();
        let f =
            |v: f64, lo: f64, hi: f64, def: f64| if v.is_finite() { v.clamp(lo, hi) } else { def };
        Self {
            temperature: f(self.temperature, 3000.0, 9000.0, d.temperature),
            saturation: f(self.saturation, 0.0, 1.5, d.saturation),
            contrast: f(self.contrast, 0.8, 1.2, d.contrast),
            gamma: f(self.gamma, 0.8, 1.2, d.gamma),
            brightness: f(self.brightness, 0.5, 1.0, d.brightness),
        }
    }

    pub fn hardware(&self) -> color::HwParams {
        color::HwParams {
            mired: color::mired(self.temperature),
            saturation: self.saturation.min(1.0),
            brightness: self.brightness,
        }
    }

    pub fn shader(&self) -> color::ShaderParams {
        color::ShaderParams {
            saturation: self.saturation.max(1.0),
            contrast: self.contrast,
            gamma: self.gamma,
        }
        .rounded()
    }
}

/// Fixed profiles. Adaptive's temperature is replaced by the time of day (see `engine`).
pub fn preset(id: ProfileId, custom: &Params) -> Params {
    match id {
        ProfileId::Natural | ProfileId::Adaptive => Params::default(),
        // Vibrance-weighted: muted colours gain, skin and already vivid colours barely move.
        ProfileId::Vivid => Params {
            saturation: 1.28,
            contrast: 1.05,
            ..Params::default()
        },
        // D65-leaning white on a cool panel, slight desaturation in hardware, and a deeper
        // tone curve (≈ 2.4 gamma, as film is mastered for a dim room).
        ProfileId::Cinema => Params {
            temperature: 6100.0,
            saturation: 0.96,
            contrast: 1.03,
            gamma: 1.08,
            brightness: 1.0,
        },
        // Crisp slightly cool white, lifted shadows for visibility, moderate punch.
        ProfileId::Gaming => Params {
            temperature: 6800.0,
            saturation: 1.14,
            contrast: 1.06,
            gamma: 0.92,
            brightness: 1.0,
        },
        ProfileId::Custom => *custom,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GameModePolicy {
    /// While Game Mode is on, drop screen-shader effects (hardware CTM keeps working).
    pub pause_shader: bool,
    /// While Game Mode is on, show the Gaming profile; the chosen profile returns after.
    pub gaming_profile: bool,
}

impl Default for GameModePolicy {
    fn default() -> Self {
        Self {
            pause_shader: true,
            gaming_profile: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub version: u32,
    pub night_light: NightLight,
    pub profile: ProfileId,
    pub custom: Params,
    pub game_mode: GameModePolicy,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub migrated_from: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: VERSION,
            night_light: NightLight::default(),
            profile: ProfileId::Natural,
            custom: Params::default(),
            game_mode: GameModePolicy::default(),
            migrated_from: None,
        }
    }
}

impl Settings {
    /// Clamps every value into range and repairs what cannot be used.
    pub fn sanitize(&mut self) {
        let d = NightLight::default();
        let nl = &mut self.night_light;
        nl.intensity = if nl.intensity.is_finite() {
            nl.intensity.clamp(0.0, 1.0)
        } else {
            d.intensity
        };
        let start = schedule::parse_hhmm(&nl.start);
        let end = schedule::parse_hhmm(&nl.end);
        match (start, end) {
            (Some(s), Some(e)) if s != e => {
                nl.start = schedule::format_hhmm(s);
                nl.end = schedule::format_hhmm(e);
            }
            _ => {
                nl.start = d.start;
                nl.end = d.end;
            }
        }
        nl.transition_minutes = nl.transition_minutes.min(120);
        if nl.override_kind == Override::None || nl.mode != NightMode::Auto {
            nl.override_kind = Override::None;
            nl.override_until = 0;
        }
        self.custom = self.custom.sanitized();
        self.version = VERSION;
    }

    pub fn schedule(&self) -> Schedule {
        let nl = &self.night_light;
        Schedule {
            start: schedule::parse_hhmm(&nl.start).unwrap_or(1140),
            end: schedule::parse_hhmm(&nl.end).unwrap_or(360),
            transition: nl.transition_minutes,
        }
    }

    /// Night Light's white point at full strength.
    pub fn night_mired(&self) -> f64 {
        let (lo, hi) = (color::mired(NEUTRAL_K), color::mired(FULL_NIGHT_K));
        lo + (hi - lo) * self.night_light.intensity
    }

    /// Merges a partial settings object (as JSON) into these settings.
    pub fn apply_patch(&mut self, patch: &serde_json::Value) -> Result<(), String> {
        let mut merged = serde_json::to_value(&*self).map_err(|e| e.to_string())?;
        merge(&mut merged, patch);
        let mut next: Settings =
            serde_json::from_value(merged).map_err(|e| format!("invalid settings: {e}"))?;
        next.sanitize();
        *self = next;
        Ok(())
    }
}

fn merge(base: &mut serde_json::Value, patch: &serde_json::Value) {
    match (base, patch) {
        (serde_json::Value::Object(b), serde_json::Value::Object(p)) => {
            for (k, v) in p {
                match b.get_mut(k) {
                    Some(slot) => merge(slot, v),
                    None => {
                        b.insert(k.clone(), v.clone());
                    }
                }
            }
        }
        (b, p) => *b = p.clone(),
    }
}

pub fn config_home() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
}

pub fn settings_path() -> Option<PathBuf> {
    config_home().map(|c| c.join("birthday").join("display.json"))
}

pub enum Loaded {
    Existing(Settings),
    /// No file yet (or an unreadable one): defaults.
    Fresh(Settings),
}

pub fn load(path: &Path) -> Loaded {
    match std::fs::read_to_string(path) {
        Ok(text) => match serde_json::from_str::<Settings>(&text) {
            Ok(mut s) => {
                s.sanitize();
                Loaded::Existing(s)
            }
            Err(e) => {
                // Keep the unreadable file for the user instead of overwriting it.
                let aside = path.with_extension("json.invalid");
                let _ = std::fs::rename(path, &aside);
                eprintln!(
                    "birthday-display: {} is invalid ({e}); kept as {}, using defaults",
                    path.display(),
                    aside.display()
                );
                Loaded::Fresh(Settings::default())
            }
        },
        Err(_) => Loaded::Fresh(Settings::default()),
    }
}

/// Atomic replace (temp file, fsync, rename) with the shell's 0600 mode.
pub fn save(path: &Path, s: &Settings) -> std::io::Result<()> {
    let dir = path
        .parent()
        .ok_or_else(|| std::io::Error::other("settings path has no parent"))?;
    std::fs::create_dir_all(dir)?;
    let mut text = serde_json::to_string_pretty(s).map_err(std::io::Error::other)?;
    text.push('\n');
    let tmp = dir.join(format!(".display.json.{}.tmp", std::process::id()));
    let result = (|| {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&tmp)?;
        f.write_all(text.as_bytes())?;
        f.sync_all()?;
        std::fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_repairs_bad_values() {
        let mut s = Settings::default();
        s.night_light.intensity = f64::NAN;
        s.night_light.start = "25:00".into();
        s.night_light.end = "06:00".into();
        s.night_light.transition_minutes = 900;
        s.custom.saturation = 9.0;
        s.custom.brightness = 0.0;
        s.sanitize();
        assert_eq!(s.night_light.intensity, 0.5);
        assert_eq!(s.night_light.start, "19:00");
        assert_eq!(s.night_light.transition_minutes, 120);
        assert_eq!(s.custom.saturation, 1.5);
        assert_eq!(s.custom.brightness, 0.5);
    }

    #[test]
    fn equal_times_fall_back_to_defaults() {
        let mut s = Settings::default();
        s.night_light.start = "08:00".into();
        s.night_light.end = "08:00".into();
        s.sanitize();
        assert_eq!(
            (s.night_light.start.as_str(), s.night_light.end.as_str()),
            ("19:00", "06:00")
        );
    }

    #[test]
    fn patch_merges_and_validates() {
        let mut s = Settings::default();
        s.apply_patch(&serde_json::json!({"nightLight": {"mode": "on", "intensity": 0.8}, "profile": "vivid"})).unwrap();
        assert_eq!(s.night_light.mode, NightMode::On);
        assert_eq!(s.night_light.intensity, 0.8);
        assert_eq!(s.night_light.start, "19:00");
        assert_eq!(s.profile, ProfileId::Vivid);
        assert!(
            s.apply_patch(&serde_json::json!({"profile": "sepia"}))
                .is_err()
        );
        assert_eq!(s.profile, ProfileId::Vivid);
    }

    #[test]
    fn override_needs_auto_mode() {
        let mut s = Settings::default();
        s.night_light.mode = NightMode::On;
        s.night_light.override_kind = Override::Off;
        s.night_light.override_until = 42;
        s.sanitize();
        assert_eq!(s.night_light.override_kind, Override::None);
    }

    #[test]
    fn round_trips_through_json() {
        let mut s = Settings {
            profile: ProfileId::Cinema,
            ..Settings::default()
        };
        s.night_light.override_kind = Override::On;
        s.night_light.override_until = 1_800_000_000;
        let text = serde_json::to_string(&s).unwrap();
        assert!(text.contains("\"override\":\"on\""));
        let back: Settings = serde_json::from_str(&text).unwrap();
        assert_eq!(back, s);
    }

    #[test]
    fn every_preset_is_within_custom_ranges() {
        for id in ProfileId::ALL {
            let p = preset(id, &Params::default());
            assert_eq!(p, p.sanitized(), "{id:?}");
        }
    }
}
