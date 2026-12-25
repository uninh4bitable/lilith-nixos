//! The wallpaper. `birthday-shell wall FILE` shows a picture or a film and takes its colours;
//! `birthday-shell wall` shows what the settings ask for, at login and when Real Wall is switched.
use crate::desk::{player, wanted};
use crate::{Result, theme};
use rustix::fs::{FlockOperation, flock};
use serde_json::{Value, json};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::Duration;

const FILMS: [&str; 4] = ["mp4", "webm", "mkv", "gif"];
const PICTURES: [&str; 4] = ["png", "jpg", "jpeg", "webp"];

fn place(name: &str) -> PathBuf {
    theme::cache().join("wallp").join(name)
}

fn is(file: &Path, kinds: &[&str]) -> bool {
    file.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| kinds.contains(&e.to_lowercase().as_str()))
}

fn works(command: &mut Command) -> bool {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

fn lilith(order: &str) -> bool {
    works(Command::new("lilithctl").args(order.split(' ')))
}

pub fn run(file: Option<&str>) -> Result<()> {
    fs::create_dir_all(place(""))?;
    // Whoever comes second would stop the film that the first one is starting.
    let turn = File::create(place("lock"))?;
    let settings = theme::settings();
    let Some(file) = file else {
        flock(&turn, FlockOperation::LockExclusive)?;
        again(&settings);
        return Ok(());
    };
    flock(&turn, FlockOperation::NonBlockingLockExclusive)
        .map_err(|_| "the one before is still on its way".into())
        .and_then(|()| take(Path::new(file), &settings))
        .inspect_err(|e| {
            // The panel that asked is gone by now.
            works(Command::new("notify-send").args([
                "-a",
                "birthday",
                "Wallpaper",
                &e.to_string(),
            ]));
        })
}

fn take(file: &Path, settings: &Value) -> Result<()> {
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    if !file.is_file() {
        return Err(format!("{name} is not there").into());
    }
    let film = is(file, &FILMS);
    if !film && !is(file, &PICTURES) {
        return Err(format!("{name} is neither a picture nor a film").into());
    }
    if real(settings) {
        return Err("Real Wall is on; the settings turn it off".into());
    }
    let file = std::path::absolute(file)?;
    let follows = settings["appearance"]["theme"] == "auto";
    hold();
    if film {
        let (first, strip) = stills(&file);
        colours(strip.as_deref().or(first.as_deref()), follows);
        if let Some(first) = first {
            still(&first);
        }
        if !play(&file, settings) {
            return Err(format!("mpvpaper does not play {name}").into());
        }
    } else {
        colours(Some(&file), follows);
        if !still(&file) {
            return Err(format!("{name} cannot be shown").into());
        }
    }
    // Now it is the one, and the shell and the login theme read which.
    theme::write(
        &place("current_wallpaper_path.txt"),
        format!("{}\n", file.display()).as_bytes(),
    )?;
    Ok(())
}

fn again(settings: &Value) {
    let real = real(settings);
    stop();
    let file = fs::read_to_string(place("current_wallpaper_path.txt")).unwrap_or_default();
    let file = Path::new(file.trim_end_matches('\n'));
    if file.is_file() {
        let film = is(file, &FILMS);
        if !real && film {
            lilith("wallpaper none");
            play(file, settings);
        } else if !real {
            still(file);
        }
        if !place("shell-palette").exists() {
            let strip = film
                .then(|| stills(file))
                .and_then(|(first, all)| all.or(first));
            colours(strip.as_deref().or((!film).then_some(file)), false);
        }
    }
    if !real {
        // Last, so it goes straight from the eye to a picture that is there.
        lilith("realwall off");
    }
}

/// The settings want Real Wall, and this Lilith has it: asking for it turns it on.
fn real(settings: &Value) -> bool {
    settings["realWall"]["enabled"] == true && lilith(&wanted(settings))
}

/// In the letters of the theme if that can be, or else as it is.
fn still(picture: &Path) -> bool {
    works(
        Command::new("python3")
            .arg(theme::scripts().join("apply-app-theme.py"))
            .arg("--raster-wallpaper")
            .arg(picture),
    ) || works(Command::new("lilithctl").arg("wallpaper").arg(picture))
}

/// The film that plays now.
struct Player(BufReader<UnixStream>);

impl Player {
    fn find() -> Option<Self> {
        let stream = UnixStream::connect(player()).ok()?;
        stream.set_read_timeout(Some(Duration::from_secs(1))).ok()?;
        Some(Self(BufReader::new(stream)))
    }

    fn ask(&mut self, command: Value) -> bool {
        let line = format!("{}\n", json!({"command": command, "request_id": 7}));
        if self.0.get_mut().write_all(line.as_bytes()).is_err() {
            return false;
        }
        // What else happens in there comes the same way.
        let mut heard = String::new();
        while self.0.read_line(&mut heard).is_ok_and(|n| n > 0) {
            let said: Value = serde_json::from_str(&heard).unwrap_or(Value::Null);
            if said["request_id"] == 7 {
                return said["error"] == "success";
            }
            heard.clear();
        }
        false
    }
}

/// Leaves the last picture of the film up while the next wallpaper is made.
fn hold() {
    if let Some(mut film) = Player::find() {
        let shot = place("last.png");
        film.ask(json!(["set_property", "pause", true]));
        if film.ask(json!([
            "screenshot-to-file",
            shot.to_string_lossy(),
            "video"
        ])) {
            still(&shot);
        }
        let _ = fs::remove_file(shot);
    }
    stop();
}

fn stop() {
    // By its socket and not by its name: another session may have a film too.
    let ours = format!("input-ipc-server={}", player().display());
    if let Some(mut film) = Player::find() {
        film.ask(json!(["quit"]));
    }
    for wait in 0..20 {
        if !works(Command::new("pgrep").args(["-f", "--", &ours])) {
            break;
        }
        if wait == 10 {
            works(Command::new("pkill").args(["-f", "--", &ours]));
        }
        sleep(Duration::from_millis(50));
    }
    let _ = fs::remove_file(player());
}

fn options(set: &Value) -> String {
    let number = |key: &str, or: f64| set[key].as_f64().filter(|v| v.is_finite()).unwrap_or(or);
    let speed = ((number("speed", 1.0) * 4.0).round() / 4.0).clamp(0.25, 2.0);
    let volume = number("volume", 50.0).round().clamp(0.0, 100.0);
    let (crop, keep) = match set["fit"].as_str() {
        Some("fit") => (0, "yes"),
        Some("stretch") => (0, "no"),
        _ => (1, "yes"),
    };
    // Decoded pictures come back to memory, or `hold` could not take one.
    format!(
        "no-config loop {}profile=low-latency vo=gpu-next gpu-context=wayland hwdec=vaapi-copy \
         speed={speed} volume={volume} panscan={crop} keepaspect={keep} \
         screenshot-high-bit-depth=no screenshot-png-compression=1 input-ipc-server={}",
        if set["sound"] == true {
            ""
        } else {
            "no-audio "
        },
        player().display()
    )
}

fn play(film: &Path, settings: &Value) -> bool {
    let mut options = options(&settings["wallpaper"]);
    // The theme's look, if a film gets one.
    if let Ok(look) = Command::new("python3")
        .arg(theme::scripts().join("apply-app-theme.py"))
        .args(["--mpv-shader-opts", "-"])
        .output()
    {
        options += " ";
        options += String::from_utf8_lossy(&look.stdout).trim();
    }
    // A scope of its own: whatever restarts the shell would take the film along. The pause is for
    // the shell to decide (desk::background), so mpvpaper has none of its own.
    let started = Command::new("systemd-run")
        .args(["--user", "--scope", "--quiet", "--", "mpvpaper", "-p", "-o"])
        .args([options.trim_end(), "*"])
        .arg(film)
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    started.is_ok()
        && (0..40).any(|_| {
            sleep(Duration::from_millis(50));
            Player::find().is_some()
        })
}

fn ffmpeg() -> Command {
    let mut c = Command::new("ffmpeg");
    c.args(["-nostdin", "-y", "-v", "error"]);
    c
}

/// The first picture of a film, which stands in until it plays, and five from all along it side by
/// side for the colours: the first is often only black.
fn stills(film: &Path) -> (Option<PathBuf>, Option<PathBuf>) {
    let (first, strip) = (
        place("video-first.png"),
        place("current_wallpaper_thumb.png"),
    );
    let _ = (fs::remove_file(&first), fs::remove_file(&strip));
    let one = ffmpeg()
        .arg("-i")
        .arg(film)
        .args(["-frames:v", "1", "-compression_level", "1", "-update", "1"])
        .arg(&first)
        .spawn();
    let long: Option<f64> = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-of",
            "csv=p=0",
            "-show_entries",
            "format=duration",
        ])
        .arg(film)
        .output()
        .ok()
        .and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse().ok());
    if let Some(long) = long {
        let mut many = ffmpeg();
        let (mut each, mut row) = (String::new(), String::new());
        for i in 0..5 {
            let at = long * (0.1 + 0.2 * f64::from(i));
            many.args(["-ss", &format!("{at:.2}")]).arg("-i").arg(film);
            each += &format!("[{i}:v]scale=320:180,setsar=1[p{i}];");
            row += &format!("[p{i}]");
        }
        let all = format!("{each}{row}hstack=inputs=5");
        works(
            many.args(["-filter_complex", &all, "-frames:v", "1", "-update", "1"])
                .arg(&strip),
        );
    }
    let _ = one.map(|mut c| c.wait());
    let there = |p: PathBuf| Some(p).filter(|p| p.is_file());
    (there(first), there(strip))
}

/// What matugen makes of a picture, and whether it is a red or a grey one. The shell is told both
/// together: it would go to the one and then to the other. Programs that have a template of
/// matugen's get it only while the theme is the wallpaper's.
fn colours(picture: Option<&Path>, follows: bool) {
    let Some(picture) = picture else {
        return;
    };
    let (next, kind) = (place("shell-palette.next"), place("shell-palette"));
    let judge = Command::new("python3")
        .arg(theme::scripts().join("wallpaper-palette.py"))
        .args([picture, &next])
        .spawn();
    let mut matugen = Command::new("matugen");
    matugen.arg("image").arg(picture);
    matugen.args(["--mode", "dark", "--prefer", "saturation", "--json", "hex"]);
    if !follows {
        matugen.arg("--dry-run");
    }
    let made = matugen.stderr(Stdio::null()).output();
    let _ = judge.map(|mut j| j.wait());
    if let Some(seeds) = made.ok().and_then(|m| seeds(&m.stdout)) {
        renew(&theme::cache().join("colors.json"), seeds.as_bytes());
    }
    if let Ok(said) = fs::read(&next) {
        renew(&kind, &said);
        let _ = fs::remove_file(next);
    }
}

fn seeds(json: &[u8]) -> Option<String> {
    let all: Value = serde_json::from_slice(json).ok()?;
    let mut out = json!({});
    for role in ["primary", "secondary", "tertiary"] {
        let c = &all["colors"][role]["dark"];
        out[role]["hex"] = c["color"].as_str().or(c.as_str())?.into();
    }
    Some(json!({ "colors": out }).to_string())
}

/// Only if it says something else, so nobody that watches it wakes up for nothing.
fn renew(path: &Path, text: &[u8]) {
    if fs::read(path).is_ok_and(|old| old == text) {
        return;
    }
    if let Err(e) = theme::write(path, text) {
        eprintln!("{}: {e}", path.display());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn film() {
        let plain = options(&Value::Null);
        assert!(plain.contains("no-audio ") && plain.contains("speed=1 volume=50 panscan=1"));
        let odd = options(&json!({"speed": 9, "volume": -3, "sound": true, "fit": "stretch"}));
        assert!(!odd.contains("no-audio"));
        assert!(odd.contains("speed=2 volume=0 panscan=0 keepaspect=no"));
        assert!(is(Path::new("/a/b.MP4"), &FILMS) && !is(Path::new("mp4"), &FILMS));
    }

    #[test]
    fn taken() {
        let made = br##"{"colors":{"primary":{"dark":{"color":"#ffb4a7"}},"secondary":{"dark":"#e7bdb6"},"tertiary":{"dark":{"color":"#dec48c"}}}}"##;
        let seeds: Value = serde_json::from_str(&seeds(made).unwrap()).unwrap();
        assert_eq!(seeds["colors"]["secondary"]["hex"], "#e7bdb6");
        assert!(super::seeds(b"nothing").is_none());
    }
}
