//! What the shell does for the rest of the desktop: the colours of the programs, the cursor and the
//! background, which follow the settings.
use crate::host::Job;
use crate::theme::{self, Rgb, hsl};
use crate::{App, Mode};
use serde_json::{Value, json};
use std::process::Command;

fn text(c: Rgb) -> String {
    alpha(c, 1.0)
}
fn alpha(c: Rgb, a: f32) -> String {
    c.iter().chain(&[a]).fold("#".into(), |s, v| {
        s + &format!("{:02x}", (v.clamp(0.0, 1.0) * 255.0).round() as u8)
    })
}
fn bare(c: Rgb) -> String {
    text(c)[..7].into()
}

/// The same description scripts/apply-app-theme.py has always been given.
fn payload(app: &App) -> Value {
    let (r, s) = (theme::roles(&app.settings), &app.settings);
    let (rofacale, crimson) = (r.id == "rofacale", r.id == "crimson" || r.id == "rofacale");
    let light = r.paper && r.id != "paper-dark-royalty";
    let look = match (
        s["wallpaper"]["ascii"] != false,
        s["wallpaper"]["tint"] == true,
    ) {
        (true, _) => "ascii",
        (_, true) => "tint",
        _ => "original",
    };
    let picture = std::fs::read_to_string(theme::cache().join("wallp/current_wallpaper_path.txt"))
        .unwrap_or_default();
    let mut raster = json!({
        "background": text(r.ground), "surface": text(r.face), "raised": text(r.raised), "deep": text(r.deep),
        "muted": text(r.muted), "secondary": text(r.secondary), "foreground": text(r.text), "accent": text(r.accent),
        "highlight": text(r.highlight), "urgent": text(r.urgent), "border": text(r.inactive), "border_focus": text(r.border),
        "wallpaper": picture.trim_end_matches('\n'),
    });
    let mut more = |on: bool, key: &str, value: Value| {
        if on {
            raster[key] = value;
        }
    };
    let ink = if r.id == "paper-dark-royalty" {
        r.accent
    } else {
        r.text
    };
    more(light, "light", true.into());
    more(r.paper, "ink", bare(ink).into());
    more(r.paper, "onAccent", text(r.on_accent).into());
    more(look != "ascii", "look", look.into());
    more(real(app), "realWall", true.into());
    let (popup, words) = if r.paper {
        (text(r.face), text(r.text))
    } else if rofacale {
        (alpha(r.face, 0.68), text(r.text))
    } else if crimson {
        ("#160b10ae".into(), "#fff5f5ff".into())
    } else {
        (
            alpha(hsl(r.tone[0], theme::to_hsl(r.accent).1 * 0.55, 0.12), 0.92),
            alpha([0.92, 0.92, 0.96], 0.90),
        )
    };
    json!({
        "raster": raster, "mode": if light { "light" } else { "dark" }, "font": "Gallant Raster Term",
        "face": text(if r.paper { r.ground } else { [0.0; 3] }),
        "text": text(r.text), "textSecondary": text(r.secondary), "textFaint": text(r.muted), "accent": text(r.accent),
        "chipBg": text(if r.paper { r.raised } else { r.tone(0.60, 0.10) }), "chipBorder": text(r.deep),
        "chipActiveBg": alpha(r.accent, 0.25), "chipActiveBorder": alpha(r.accent, 0.40),
        "popupFace": popup, "popupText": words,
        // The inks of the flesh, as grid.rs numbers them: the terminal wears the same.
        "inks": theme::palette(s).map(|c| c & 0xFF_FFFF).to_vec(),
        "greeter": {"theme": r.id, "clock24": s["clock"]["show24Hour"], "clockSeconds": s["clock"]["showSeconds"],
            "reduceMotion": s["animations"]["reduceMotion"], "motionScale": theme::scale(&json!({"animations": {"speed": s["animations"]["speed"]}}))},
    })
}

/// Tells the compositor its colours, the wall's among them. At once, or the wall would for a while be
/// that of another theme than what grows on it.
pub fn colours(app: &mut App) {
    let r = theme::roles(&app.settings);
    let mut all =
        "# Written by Birthday (desk.rs); `lilithctl reload-colors` applies it.\n".to_string();
    for (key, colour) in [
        ("background", Some(r.ground)),
        ("surface", Some(r.face)),
        ("foreground", Some(r.text)),
        ("muted", Some(r.muted)),
        ("accent", Some(r.accent)),
        ("urgent", Some(r.urgent)),
        ("border", Some(r.inactive)),
        ("border_focus", Some(r.border)),
        // The inverted ground; without it Lilith takes the brightest role.
        ("wall", r.wall()),
        // Not a compositor colour (Lilith skips unknown names): the video shader's middle tone.
        ("deep", Some(r.deep)),
    ] {
        if let Some(c) = colour {
            all += &format!("{key} = {}\n", text(c));
        }
    }
    let path = theme::xdg("XDG_CONFIG_HOME", ".config").join("lilith/palette");
    if std::fs::read_to_string(&path).is_ok_and(|old| old == all) {
        return;
    }
    if theme::write(&path, all.as_bytes()).is_ok() {
        app.host.order("reload-colors");
    }
}

/// Tells the programs, once for each time something they use has changed.
pub fn export(app: &mut App) {
    let new = payload(app).to_string();
    if new != app.exported {
        app.exported = new.clone();
        app.host.fetch(
            Job::Export,
            String::new(),
            Command::new("python3")
                .arg(theme::scripts().join("apply-app-theme.py"))
                .arg(new),
        );
    }
    if std::env::var("XCURSOR_THEME").is_ok_and(|t| t == "Birthday-Parasite") {
        let r = theme::roles(&app.settings);
        let inks = json!({"background": text(r.ground), "foreground": text(r.text), "deep": text(r.deep), "accent": text(r.accent), "highlight": text(r.highlight)}).to_string();
        let still = !app.motion(); // also in Game Mode
        let new = [if still { "pause" } else { "run" }.to_string(), inks];
        if new != app.cursor {
            app.host.fetch(
                Job::Export,
                String::new(),
                Command::new("birthday-parasite").arg("sync").args(&new),
            );
            app.cursor = new;
        }
    }
}

/// Where the film of the background listens.
pub fn player() -> std::path::PathBuf {
    theme::cache().join("wallp/mpvpaper.sock")
}

/// The background is a video.
pub fn playing() -> bool {
    player().exists()
}

pub fn real(app: &App) -> bool {
    app.settings["realWall"]["enabled"] == true && !app.host.wall.is_empty()
}

/// The windows and the canvas take as long as the rest.
pub fn pace(app: &mut App) {
    let want = format!("animations {}", theme::scale(&app.settings).max(0.01));
    if want != app.asked_pace {
        app.host.order(&want);
        app.asked_pace = want;
    }
}

/// Real Wall as the settings want it, in the words of the compositor.
pub fn wanted(settings: &Value) -> String {
    let set = &settings["realWall"];
    let pick = |key: &str, yes, no| if set[key] == true { yes } else { no };
    format!(
        "realwall on {} {} {}",
        set["object"].as_str().unwrap_or("ring"),
        pick("spin", "spin", "reactive"),
        pick("inverted", "inverted", "normal")
    )
}

/// Keeps the background the one the settings ask for, and a video still when nobody can see it.
pub fn background(app: &mut App) {
    if app.host.wall.is_empty() {
        return;
    }
    if real(app)
        && app
            .panel
            .as_ref()
            .is_some_and(|p| p.mode == Mode::Wallpaper)
    {
        app.close();
    }
    let want = if real(app) {
        wanted(&app.settings)
    } else {
        "realwall off".into()
    };
    if want != app.host.wall && want != app.asked_wall {
        app.asked_wall = want.clone();
        if real(app) && app.host.wall != "realwall off" {
            app.host.order(&want);
        } else {
            // As at login: it stops a film or brings the picture back.
            app.host.own("wall");
        }
    } else if want == app.host.wall {
        app.asked_wall.clear();
    }
    if real(app) || !playing() {
        return;
    }
    let wall = &app.settings["wallpaper"];
    let apps: Vec<&str> = wall["pauseApps"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let hold =
        app.host.game()
            || app.host.windows.iter().any(|(id, full)| {
                *full && wall["pauseWhen"] != "never" || apps.contains(&id.as_str())
            });
    if hold != app.held_video {
        app.held_video = hold;
        use std::io::Write;
        if let Ok(mut s) = std::os::unix::net::UnixStream::connect(player()) {
            let _ = s.write_all(
                format!("{{\"command\":[\"set_property\",\"pause\",{hold}]}}\n").as_bytes(),
            );
        }
    }
}

/// How the video plays, after its settings changed.
pub fn video(app: &App) {
    use std::io::Write;
    let Ok(mut s) = std::os::unix::net::UnixStream::connect(player()) else {
        return;
    };
    let w = &app.settings["wallpaper"];
    let fit = w["fit"].as_str().unwrap_or("fill");
    for (name, value) in [
        ("speed", w["speed"].clone()),
        ("volume", w["volume"].clone()),
        ("aid", json!(if w["sound"] == true { "auto" } else { "no" })),
        ("panscan", json!(i32::from(fit == "fill"))),
        ("keepaspect", json!(fit != "stretch")),
    ] {
        let _ = s.write_all(
            format!("{}\n", json!({"command": ["set_property", name, value]})).as_bytes(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::hex;

    #[test]
    fn colours() {
        assert_eq!(text(hex("#120102").unwrap()), "#120102ff");
        assert_eq!(alpha([0.92, 0.92, 0.96], 0.90), "#ebebf5e6");
    }
}
