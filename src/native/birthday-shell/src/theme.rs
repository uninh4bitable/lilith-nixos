//! The colours of the active theme (Settings, Appearance), as inks. The same roles as the rest of
//! the desktop: a fixed set, a fixed hue, or the one of the wallpaper.
use crate::grid::*;
use real_wall::ink::Ink;
use serde_json::Value;
use std::path::{Path, PathBuf};

pub type Rgb = [f32; 3];

pub fn xdg(var: &str, home: &str) -> PathBuf {
    std::env::var_os(var)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(home))
}
pub fn config() -> PathBuf {
    xdg("XDG_CONFIG_HOME", ".config").join("birthday")
}
pub fn cache() -> PathBuf {
    xdg("XDG_CACHE_HOME", ".cache").join("birthday")
}
pub fn state() -> PathBuf {
    xdg("XDG_STATE_HOME", ".local/state").join("birthday")
}
pub fn runtime() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_default()
}
/// Where the scripts of the shell are.
pub fn scripts() -> PathBuf {
    std::env::var_os("BIRTHDAY_SCRIPTS")
        .map(PathBuf::from)
        .unwrap_or_else(|| xdg("XDG_CONFIG_HOME", ".config").join("birthday/shell/scripts"))
}

/// The settings, over what each of them is when the file does not say.
pub fn settings() -> Value {
    fn over(base: &mut Value, top: Value) {
        match (base, top) {
            (Value::Object(base), Value::Object(top)) => {
                for (k, v) in top {
                    over(base.entry(k).or_insert(Value::Null), v);
                }
            }
            (base, top) => *base = top,
        }
    }
    let mut all: Value = serde_json::from_str(include_str!(
        "../../../config/birthday/shell/settings.default.json"
    ))
    .unwrap_or(Value::Null);
    let own = read_json(&config().join("settings.json"));
    if own.is_object() {
        over(&mut all, own);
    }
    all
}

pub fn read_json(path: &Path) -> Value {
    std::fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or(Value::Null)
}

/// Replaces a file whole, so nobody reads half of it.
pub fn write(path: &Path, text: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let new = path.with_extension(format!("{}.tmp", std::process::id()));
    std::fs::write(&new, text)?;
    std::fs::rename(new, path)
}

pub fn hex(text: &str) -> Option<Rgb> {
    let v = u32::from_str_radix(text.strip_prefix('#')?.get(..6)?, 16).ok()?;
    Some([16, 8, 0].map(|s| (v >> s & 0xFF) as f32 / 255.0))
}

pub fn hsl(hue: f32, s: f32, l: f32) -> Rgb {
    let a = s * l.min(1.0 - l);
    [0.0, 8.0, 4.0].map(|n| {
        let k = (n + hue.rem_euclid(1.0) * 12.0) % 12.0;
        l - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
    })
}

pub fn to_hsl([r, g, b]: Rgb) -> (f32, f32, f32) {
    let (top, low) = (r.max(g).max(b), r.min(g).min(b));
    let (l, d) = ((top + low) / 2.0, top - low);
    if d < 1e-4 {
        return (0.0, 0.0, l);
    }
    let hue = if top == r {
        (g - b) / d
    } else if top == g {
        2.0 + (b - r) / d
    } else {
        4.0 + (r - g) / d
    };
    (
        (hue / 6.0).rem_euclid(1.0),
        d / (1.0 - (2.0 * l - 1.0).abs()),
        l,
    )
}

fn blend(from: Rgb, to: Rgb, part: f32) -> Rgb {
    std::array::from_fn(|i| from[i] + (to[i] - from[i]) * part)
}

fn shine(c: Rgb) -> f32 {
    0.2126 * c[0].powf(2.2) + 0.7152 * c[1].powf(2.2) + 0.0722 * c[2].powf(2.2)
}

/// Every role of a theme, as the rest of the desktop has them too (desk.rs).
#[derive(Clone, Copy)]
pub struct Roles {
    pub id: &'static str,
    pub ground: Rgb,
    pub face: Rgb,
    pub raised: Rgb,
    pub deep: Rgb,
    pub text: Rgb,
    pub secondary: Rgb,
    pub muted: Rgb,
    pub accent: Rgb,
    pub highlight: Rgb,
    pub border: Rgb,
    pub inactive: Rgb,
    pub on_accent: Rgb,
    pub urgent: Rgb,
    pub paper: bool,
    /// Hue, chroma and neutral lift of what is not said above.
    pub tone: [f32; 3],
}

impl Roles {
    pub fn tone(&self, s: f32, l: f32) -> Rgb {
        hsl(self.tone[0], (s * self.tone[1]).min(1.0), l)
    }

    /// The ground of the inverted wall, where the light of the theme would glare over a whole screen.
    pub fn wall(&self) -> Option<Rgb> {
        (self.id == "rofacale").then_some([82.0 / 255.0, 0.0, 0.0])
    }
}

/// Ground, face, raised, deep, text, secondary, muted, accent, highlight, border, inactive, ink on
/// the accent, urgent.
const SETS: [(&str, [&str; 13]); 5] = [
    (
        "rofacale",
        [
            "#060001", "#120102", "#1a0104", "#58000f", "#e80c2c", "#c40c2a", "#b00a25", "#8c001a",
            "#c80025", "#a8001f", "#120102", "#060001", "#ff1a38",
        ],
    ),
    (
        "paper-coffee",
        [
            "#f6efe6", "#f6efe6", "#ede3d6", "#d6cabc", "#5b4b3c", "#6e5d4c", "#8a7967", "#5b4b3c",
            "#7a6552", "#5b4b3c", "#8a7967", "#f6efe6", "#a33a2a",
        ],
    ),
    (
        "paper-royal",
        [
            "#ffffff", "#ffffff", "#f7eceb", "#ead4d2", "#772a29", "#8e4442", "#a66a67", "#772a29",
            "#963a38", "#772a29", "#a66a67", "#ffffff", "#c8102e",
        ],
    ),
    (
        "paper-soft-earth",
        [
            "#fdf4f3", "#fdf4f3", "#eef0ea", "#d8e5dd", "#3f6355", "#557a6a", "#6f8f81", "#6f9183",
            "#5a7c6e", "#8caa9d", "#a3bcb1", "#fdf4f3", "#b5473a",
        ],
    ),
    (
        "paper-dark-royalty",
        [
            "#772a29", "#772a29", "#642322", "#501b1b", "#ead4d2", "#d4afab", "#bb8985", "#000000",
            "#2a0e0e", "#000000", "#2a0e0e", "#ead4d2", "#f4c46a",
        ],
    ),
];
pub const THEMES: [&str; 19] = [
    "auto",
    "crimson",
    "rofacale",
    "orange",
    "yellow",
    "lime",
    "green",
    "teal",
    "cyan",
    "blue",
    "purple",
    "magenta",
    "pink",
    "gray",
    "white",
    "paper-coffee",
    "paper-royal",
    "paper-soft-earth",
    "paper-dark-royalty",
];
/// Hue, chroma, neutral lift.
const HUES: [(&str, [f32; 3]); 13] = [
    ("crimson", [0.994, 1.0, 0.0]),
    ("orange", [0.075, 1.0, 0.0]),
    ("yellow", [0.14, 1.0, 0.0]),
    ("lime", [0.24, 0.9, 0.0]),
    ("green", [0.36, 0.85, 0.0]),
    ("teal", [0.46, 0.85, 0.0]),
    ("cyan", [0.52, 1.0, 0.0]),
    ("blue", [0.6, 1.0, 0.15]),
    ("purple", [0.75, 0.85, 0.3]),
    ("magenta", [0.83, 0.85, 0.1]),
    ("pink", [0.93, 0.9, 0.12]),
    ("gray", [0.0, 0.0, 0.45]),
    ("white", [0.0, 0.0, 1.0]),
];

pub fn roles(settings: &Value) -> Roles {
    let palette = std::fs::read_to_string(cache().join("wallp/shell-palette")).unwrap_or_default();
    let chosen = settings["appearance"]["theme"].as_str().unwrap_or("auto");
    let mut id = THEMES.into_iter().find(|t| *t == chosen).unwrap_or("auto");
    if id == "auto" && palette.split_whitespace().next() == Some("crimson") {
        id = "rofacale";
    }
    if let Some((_, set)) = SETS.iter().find(|s| s.0 == id) {
        let [
            ground,
            face,
            raised,
            deep,
            text,
            secondary,
            muted,
            accent,
            highlight,
            border,
            inactive,
            on_accent,
            urgent,
        ] = set.map(|c| hex(c).unwrap());
        let tone = [
            if id == "rofacale" {
                0.969
            } else {
                to_hsl(accent).0
            },
            1.0,
            0.0,
        ];
        return Roles {
            id,
            ground,
            face,
            raised,
            deep,
            text,
            secondary,
            muted,
            accent,
            highlight,
            border,
            inactive,
            on_accent,
            urgent,
            paper: id != "rofacale",
            tone,
        };
    }
    let tone = if let Some((_, tone)) = HUES.iter().find(|h| h.0 == id) {
        *tone
    } else {
        let seed = read_json(&cache().join("colors.json"));
        let seed = seed["colors"]["primary"]["hex"]
            .as_str()
            .and_then(hex)
            .unwrap_or(hex("#a68cd9").unwrap());
        let (hue, s, _) = to_hsl(seed);
        let lively = palette.split_once("colourfulness=").and_then(|(_, v)| {
            v.split(|c: char| !c.is_ascii_digit() && c != '.')
                .next()?
                .parse::<f32>()
                .ok()
        });
        let neutral = lively.map_or(0.0, |v| 1.0 - ((v - 0.04) * 2.5).clamp(0.0, 1.0));
        [
            if s < 1e-3 { 0.994 } else { hue },
            (s * 1.6).clamp(0.3, 1.0) * (1.0 - neutral),
            neutral,
        ]
    };
    let of = |s: f32, l: f32| hsl(tone[0], (s * tone[1]).min(1.0), l);
    let (ground, face, accent) = (
        of(0.57, 0.027),
        of(0.55, 0.075),
        of(0.96, 0.60 + 0.32 * tone[2]),
    );
    Roles {
        id,
        ground,
        face,
        raised: of(0.60, 0.12),
        deep: of(0.66, 0.21),
        text: of(0.73, 0.555 + 0.22 * tone[2]),
        secondary: of(0.66, 0.47 + 0.16 * tone[2]),
        muted: of(0.60, 0.38 + 0.10 * tone[2]),
        accent,
        highlight: accent,
        border: accent,
        inactive: face,
        on_accent: ground,
        urgent: hsl(0.012, 1.0, 0.68),
        paper: false,
        tone,
    }
}

/// How long everything that moves on the desktop takes, against what it was made for. 0: it is there
/// at once.
pub fn scale(settings: &Value) -> f32 {
    let set = &settings["animations"];
    match set["speed"].as_str() {
        _ if set["reduceMotion"] == true => 0.0,
        Some("slow") => 1.8,
        Some("fast") => 0.5,
        Some("instant") => 0.0,
        _ => 1.0,
    }
}

/// How fast the clock of it runs then. 0: it stands still.
pub fn tempo(settings: &Value) -> f32 {
    match scale(settings) {
        0.0 => 0.0,
        s => 1.0 / s,
    }
}

/// What the shell is printed with. It is a part of the wall and prints as that does: on black, or with
/// inverted colours on the light of the theme. Without the wall a paper theme is paper.
fn ink(settings: &Value, r: &Roles) -> Ink {
    let set = &settings["realWall"];
    let on = set["enabled"] == true;
    let of = |c: Rgb| pack(c) & 0x00FF_FFFF;
    let ink = Ink::of(
        of(r.text),
        of(r.accent),
        of(r.muted),
        of(r.ground),
        r.wall().map(of),
        if on { set["inverted"] == true } else { r.paper },
    );
    if on || !r.paper {
        return ink;
    }
    let text = of(r.text);
    Ink {
        ground: of(r.ground),
        light: text,
        pale: text,
        ..ink
    }
}

fn pack(c: Rgb) -> u32 {
    c.iter().fold(0xFF, |v, c| {
        v << 8 | (c.clamp(0.0, 1.0) * 255.0).round() as u32
    })
}

/// From this on black can be read better on it than white.
const BRIGHT: f32 = 0.18;

pub fn palette(settings: &Value) -> Palette {
    let r = roles(settings);
    let ink = ink(settings, &r);
    let of = |c: u32| [16, 8, 0].map(|s| (c >> s & 0xFF) as f32 / 255.0);
    let ground = of(ink.ground);
    let spread = |c: Rgb| c[0].max(c[1]).max(c[2]) - c[0].min(c[1]).min(c[2]);
    let day = shine(ground) > BRIGHT;
    let blood = match of(ink.blood) {
        // A theme without a colour.
        c if spread(c) < 0.01 => [0.64; 3],
        c => c,
    };
    let (pale, strong) = if day {
        (of(ink.light), blend(of(ink.light), ground, 0.30))
    } else if shine(of(ink.pale)) > shine(ground) {
        (of(ink.pale), blood)
    } else {
        // Printed in black on a dark ground: what is to be read has to shine.
        (blend(blood, [1.0; 3], 0.82), blood)
    };
    let (rose, pink) = (
        blend(pale, strong, 1.0 / 3.0),
        blend(pale, strong, 2.0 / 3.0),
    );
    let urgent = [r.urgent, blend(r.urgent, [0.0; 3], 0.55), [1.0; 3]]
        .into_iter()
        .find(|c| contrast(*c, ground) > 3.0)
        .unwrap_or(pale);
    let mut inks = [0u32; INKS];
    for (ink, colour) in [
        (GROUND, ground),
        (PALE, pale),
        (ROSE, rose),
        (PINK, pink),
        (BLOOD, strong),
        (DUSK, blend(ground, strong, 0.42)),
        (URGENT, urgent),
        (FAINT, blend(ground, pink, 0.62)),
    ] {
        inks[ink as usize] = pack(colour);
    }
    // Muscle, gut, what has gone off, and veins.
    let meat = ["#c22a1b", "#d06a55", "#857329", "#7d3059"].map(|c| hex(c).unwrap());
    let raw = hex("#c4211a").unwrap();
    if day {
        // On an inverted wall the colour of the theme is the ground, and its ink is not that of flesh.
        let own = match settings["realWall"]["enabled"] == true {
            true => {
                let of = |c: Rgb| pack(c) & 0x00FF_FFFF;
                Ink::of(
                    of(r.text),
                    of(r.accent),
                    of(r.muted),
                    of(r.ground),
                    None,
                    false,
                )
                .blood
            }
            false => ink.blood,
        };
        lay_by_day(&mut inks, ground, of(own));
        return inks;
    }
    let mut lay = |night: Rgb, raw: Rgb, kinds: [(Rgb, Rgb); KINDS as usize]| {
        for (kind, (body, wet)) in kinds.into_iter().enumerate() {
            for shade in 0..SHADES as usize {
                let v = shade as f32 / (SHADES - 1) as f32;
                let body = blend(raw, body, ((v - 0.12) / 0.34).clamp(0.0, 1.0));
                let c = if v < 0.72 {
                    blend(night, body, 0.16 + v / 0.72 * 0.84)
                } else {
                    blend(body, wet, (v - 0.72) / 0.28)
                };
                let at = kind * SHADES as usize + shade;
                inks[FLESH as usize + at] = pack(c);
                let under = 0.09 + 0.62 * v.powf(1.3);
                inks[UNDER as usize + at] = pack(blend(night, body, under));
            }
        }
    };
    let night = ground.map(|v| v * 0.2);
    // Every theme is another state of the same meat: raw in a red one, starved of air in a blue one,
    // rotten in a green one, bled dry in one without a colour. What the folds hide is raw in all of
    // them, so it is never only a coloured thing.
    let most = blood.iter().fold(0.01f32, |a, b| a.max(*b));
    // Red against red would not be seen: there the veins are livid.
    let warm = ((blood[0] - blood[1].max(blood[2])) / most * 1.6).clamp(0.0, 1.0);
    let vein = blend(raw, meat[3], warm);
    // Without blood it is pale. And no colour is as strong as red when it is as dark.
    let drained = 1.0 - (spread(blood) / most * 2.0).min(1.0);
    let kinds = [
        (meat[0], "#f6cbbd", 0.80, 1.0),
        (meat[1], "#ffe6d2", 0.42, 0.45),
        (meat[2], "#dfe494", 0.40, 0.0),
        (vein, "#e6b4c4", 0.12, 0.0),
    ];
    // On a wall that has a ground of its own there is no other colour than that.
    let one = if ground == [0.0; 3] { 0.0 } else { 0.75 };
    let kinds = kinds.map(|(body, wet, theme, pales)| {
        // As bright as what it takes the place of.
        let even = (shine(body) / shine(blood).max(0.001)).powf(1.0 / 2.2)
            * (1.0 + pales * (0.5 * (1.0 - warm)).max(drained));
        let theme = theme + (1.0 - theme) * one;
        let body = blend(body, blood.map(|v| (v * even).min(1.0)), theme);
        (
            body,
            blend(blend(hex(wet).unwrap(), rose, 0.60), blood, one * 0.6),
        )
    });
    lay(night, raw, kinds);
    inks
}

/// The flesh on a light ground. It is no print there, as the wall is, but lit from above as anywhere: raw meat,
/// nearly black in the folds and wet where the light falls. asc_day() of the compositor
/// (`src/window_ascii.h`) mixes the same for the guts that come out of the bar.
fn lay_by_day(inks: &mut Palette, ground: Rgb, blood: Rgb) {
    let kinds = [
        ([0.84, 0.11, 0.10], [1.0, 0.80, 0.74], 0.34, 0.44),
        ([0.92, 0.44, 0.35], [1.0, 0.93, 0.86], 0.18, 0.58),
        ([0.66, 0.50, 0.20], [0.98, 0.96, 0.66], 0.12, 0.44),
        ([0.44, 0.10, 0.28], [0.93, 0.68, 0.78], 0.20, 0.44),
    ];
    // A theme without a colour leaves the meat as red as it is.
    let most = blood.iter().fold(0.01f32, |a, b| a.max(*b));
    let hue = 1.0 - blood.iter().fold(1.0f32, |a, b| a.min(*b)) / most;
    for (kind, (meat, wet, theme, much)) in kinds.into_iter().enumerate() {
        let own = blend(meat, blood, theme * hue);
        // Always darker than what it lies on.
        let even = (much * shine(ground) / shine(own).max(0.001))
            .min(1.0)
            .powf(1.0 / 2.2);
        let body = own.map(|v| v * even);
        let dark = body.map(|v| v * 0.10);
        for shade in 0..SHADES as usize {
            let v = shade as f32 / (SHADES - 1) as f32;
            let (lit, high) = ((v / 0.62).min(1.0).powf(1.25), ((v - 0.62) / 0.38).max(0.0));
            let ink = blend(dark.map(|v| v * 2.4), body.map(|v| v * 1.12), lit);
            let under = blend(dark, body.map(|v| v * 0.60), lit);
            let at = kind * SHADES as usize + shade;
            inks[FLESH as usize + at] = pack(blend(ink, wet, (high * 0.92 + 0.08 * lit).min(1.0)));
            inks[UNDER as usize + at] = pack(blend(under, body, high * 0.75));
        }
    }
}

fn contrast(a: Rgb, b: Rgb) -> f32 {
    let (a, b) = (shine(a) + 0.05, shine(b) + 0.05);
    a.max(b) / a.min(b)
}

/// Whether the letters are darker than what they stand on.
pub fn bright(inks: &Palette) -> bool {
    let c = inks[GROUND as usize];
    shine([16, 8, 0].map(|s| (c >> s & 0xFF) as f32 / 255.0)) > BRIGHT
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Under every theme it stands on the ground of the wall, and can be read there.
    #[test]
    fn of_the_wall() {
        let of = |c: u32| [16, 8, 0].map(|s| (c >> s & 0xFF) as f32 / 255.0);
        for theme in THEMES {
            for (on, inverted) in [(false, false), (true, false), (true, true)] {
                let settings = serde_json::json!({"appearance": {"theme": theme},
                    "realWall": {"enabled": on, "inverted": inverted}});
                let inks = palette(&settings);
                let r = roles(&settings);
                let ground = of(inks[GROUND as usize]);
                match (on, inverted) {
                    (true, false) => assert_eq!(ground, [0.0; 3], "{theme}"),
                    (true, true) => {
                        assert!(ground != [0.0; 3], "{theme}");
                        assert!(r.wall().is_none_or(|w| pack(w) == inks[GROUND as usize]));
                    }
                    _ => assert_eq!(ground != [0.0; 3], r.paper, "{theme}"),
                }
                for (ink, least) in [
                    (PALE, 5.0),
                    (ROSE, 4.0),
                    (PINK, 3.0),
                    (URGENT, 3.0),
                    (FAINT, 1.6),
                ] {
                    let seen = contrast(of(inks[ink as usize]), ground);
                    assert!(seen >= least, "{theme} {on} {inverted}: ink {ink} {seen}");
                }
                if !bright(&inks) {
                    continue;
                }
                // By day the words that lie on flesh are written in what is wet (body.rs, on_meat).
                let ink = |i: u8| of(inks[i as usize]);
                for kind in 0..KINDS {
                    for shade in 0..=4 {
                        let under = ink(UNDER + kind * SHADES + shade);
                        for wet in [
                            FLESH + 2 * SHADES - 1,
                            FLESH + 2 * SHADES - 3,
                            FLESH + 3 * SHADES - 1,
                        ] {
                            let seen = contrast(ink(wet), under);
                            assert!(
                                seen >= 4.5,
                                "{theme} {inverted}: {wet} on {kind} {shade}: {seen}"
                            );
                        }
                    }
                    // The terminal takes its colours from the shades that can be read on the ground.
                    let least =
                        (0..SHADES).map(|s| contrast(ink(FLESH + kind * SHADES + s), ground));
                    let most = least.fold(0.0f32, f32::max);
                    // On a deep ground not even black is far from it.
                    let far = (0.8 * contrast([0.0; 3], ground)).min(7.0);
                    assert!(
                        most >= far,
                        "{theme} {inverted}: tissue {kind} {most} of {far}"
                    );
                }
                // What drips is only seen, not read.
                let seen = contrast(ink(FLESH + 4), ground);
                let least = (0.3 * contrast([0.0; 3], ground)).min(3.0);
                assert!(seen >= least, "{theme} {inverted}: drip {seen} of {least}");
            }
        }
    }
}
