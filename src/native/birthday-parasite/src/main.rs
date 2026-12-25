mod creature;
mod flesh;
mod gaster;
mod ink;
mod pack;
mod theme;
use std::{
    env, fs,
    io::{Error, Result},
    path::{Path, PathBuf},
    process::Command,
};

fn xdg(key: &str, fallback: &str) -> Result<PathBuf> {
    if let Some(p) = env::var_os(key)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
    {
        return Ok(p);
    }
    Ok(
        PathBuf::from(env::var_os("HOME").ok_or_else(|| Error::other("missing HOME"))?)
            .join(fallback),
    )
}

// GTK ignores identical name/size pairs. Both names resolve through the
// published link and are owned only while the installer controls the setting.
fn refresh_gtk() {
    const SCHEMA: &str = "org.gnome.desktop.interface";
    let Ok(read) = Command::new("gsettings")
        .args(["get", SCHEMA, "cursor-theme"])
        .output()
    else {
        return;
    };
    let name = match read.stdout.trim_ascii() {
        b"'Birthday-Parasite-A'" => "Birthday-Parasite-B",
        b"'Birthday-Parasite-B'" => "Birthday-Parasite-A",
        _ => return,
    };
    let _ = Command::new("gsettings")
        .args(["set", SCHEMA, "cursor-theme", name])
        .status();
    if let Ok(size) = env::var("XCURSOR_SIZE") {
        let _ = Command::new("gsettings")
            .args(["set", SCHEMA, "cursor-size", &size])
            .status();
    }
}

fn reload() -> Result<()> {
    if Command::new("lilithctl")
        .arg("reload-cursor")
        .status()?
        .success()
    {
        return Ok(());
    }
    Err(Error::other(
        "reload-cursor unavailable, saved for next session",
    ))
}

fn sync(motion: &str, roles: &str) -> Result<()> {
    let flag = xdg("XDG_CONFIG_HOME", ".config")?.join("lilith/parasite");
    if !flag.is_file() || env::var("XCURSOR_THEME").as_deref() != Ok(theme::THEME) {
        return Ok(());
    }
    let pref = fs::read_to_string(flag)?;
    let moves = motion == "run" && pref.split_whitespace().next() != Some("still");
    let root = xdg("XDG_DATA_HOME", ".local/share")?.join("icons");
    let ink = ink::palette(roles)?;
    // Leave a session that began with an older generation alone until it ends.
    if !theme::hot_swap(&root)? {
        theme::render(&root, &ink, moves, true)?;
        return if theme::older_motion(&root, moves)? {
            reload()
        } else {
            Ok(())
        };
    }
    let pending = root.join(theme::RELOAD);
    let change = theme::render(&root, &ink, moves, false)?;
    if change == theme::Change::Images || pending.is_file() {
        fs::write(&pending, [])?;
        refresh_gtk();
        reload()?;
        return fs::remove_file(pending);
    }
    if change == theme::Change::Motion {
        reload()?;
    }
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    match args.as_slice() {
        [op, root, palette, profile]
            if matches!(op.as_str(), "render" | "stage")
                && matches!(profile.as_str(), "loop" | "still") =>
        {
            let ink = ink::palette(&fs::read_to_string(palette)?)?;
            theme::render(Path::new(root), &ink, profile != "still", op == "stage")?;
            Ok(())
        }
        [op, motion, roles] if op == "sync" => sync(motion, roles),
        _ => Err(Error::other(
            "usage: birthday-parasite render|stage ICON_ROOT APP_THEME_JSON loop|still | sync run|pause RASTER_JSON",
        )),
    }
}
