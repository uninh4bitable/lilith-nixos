//! Publishes one complete theme per palette behind a single symlink.
use crate::{
    creature::{NAMES, hot},
    ink::Inks,
    pack::{self, VERSION, canon},
};
use rustix::fs::{FlockOperation, flock};
use std::{
    fs,
    io::{Error, ErrorKind, Result},
    os::unix::fs::symlink,
    path::{Path, PathBuf},
};

pub const THEME: &str = "Birthday-Parasite";
const STORE: &str = ".birthday-parasite";
/// Published by `config/lilith/session.sh` before the next compositor starts.
const NEXT: &str = "next";
/// Settings and clients have not caught up with the published set yet.
pub const RELOAD: &str = ".birthday-parasite/reload";

/// What a publication changed for programs that are already running.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Nothing,
    /// Same images: only the compositor starts or stops the clock.
    Motion,
    Images,
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, bytes)?;
    fs::rename(tmp, path)
}

/// Sprites do not depend on the palette: grown once, then only linked.
fn geometry(store: &Path) -> Result<Vec<u8>> {
    let path = store.join(format!("pack-{VERSION}"));
    if let Ok(old) = fs::read(&path)
        && pack::stills(&old).is_some()
    {
        return Ok(old);
    }
    let new = pack::sprites();
    write_atomic(&path, &new)?;
    Ok(new)
}

fn build(target: &Path, sprites: &[u8], moves: bool, ink: &Inks) -> Result<()> {
    let dir = target.join("cursors");
    fs::create_dir_all(&dir)?;
    // wlroots decodes a fresh copy of each alias, even a symlink. Keep
    // the compositor's view in this same atomic publication.
    let view = target.join("lilith/cursors");
    fs::create_dir_all(&view)?;
    symlink(format!("../../pack-{VERSION}"), target.join("lilith/pack"))?;
    fs::write(target.join("lilith/inks"), pack::inks(ink, moves))?;
    let stills = pack::stills(sprites).ok_or_else(|| Error::other("unreadable sprites"))?;
    for ((name, line), still) in canon().zip(NAMES.lines()).zip(&stills) {
        fs::write(dir.join(name), pack::xcursor(still, hot(name), ink))?;
        symlink(format!("../../cursors/{name}"), view.join(name))?;
        for alias in line.split_ascii_whitespace().skip(1) {
            symlink(name, dir.join(alias))?;
            if matches!(alias, "dnd-ask" | "all-resize") {
                symlink(name, view.join(alias))?;
            }
        }
    }
    fs::write(
        target.join("index.theme"),
        "[Icon Theme]\nName=Birthday Parasite\nComment=A 24 px symbiote in the Rofacale palette\nExample=left_ptr\n",
    )
}

fn managed(path: &Path) -> Result<Option<PathBuf>> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
        Ok(_) => {
            let to = fs::read_link(path)?;
            if to.parent() != Some(Path::new(STORE)) {
                return Err(Error::other("foreign cursor link"));
            }
            Ok(Some(to))
        }
    }
}

fn point(link: &Path, to: &Path, store: &Path) -> Result<()> {
    let tmp = store.join("publish");
    if tmp.is_symlink() {
        fs::remove_file(&tmp)?;
    }
    symlink(to, &tmp)?;
    fs::rename(tmp, link)
}

fn still(set: &Path) -> String {
    set.to_string_lossy().replacen("-loop-", "-still-", 1)
}

/// Whether a running compositor can take this version's sprites. Lilith maps
/// a new pack on reload since version 6; before that only at login.
pub fn hot_swap(root: &Path) -> Result<bool> {
    Ok(managed(&root.join(THEME))?.is_none_or(|set| {
        set.file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| {
                n.strip_prefix("set-v")?
                    .split('-')
                    .next()?
                    .parse::<u32>()
                    .ok()
            })
            .is_some_and(|v| v >= 6)
    }))
}

/// Starts or stops a session that still shows another version, if that
/// version left both sets behind. Returns whether the link moved.
pub fn older_motion(root: &Path, moves: bool) -> Result<bool> {
    let current = root.join(THEME);
    let Some(old) = managed(&current)? else {
        return Ok(false);
    };
    let mut to = still(&old);
    if moves {
        to = to.replacen("-still-", "-loop-", 1);
    }
    let to = PathBuf::from(to);
    if to == old || !root.join(&to).join("index.theme").is_file() {
        return Ok(false);
    }
    point(&current, &to, &root.join(STORE))?;
    Ok(true)
}

/// A `staged` set waits for the next login, leaving the files of the
/// running session alone.
pub fn render(root: &Path, ink: &Inks, moves: bool, staged: bool) -> Result<Change> {
    let dir = root.join(STORE);
    fs::create_dir_all(&dir)?;
    let lock = fs::File::create(dir.join("lock"))?;
    flock(&lock, FlockOperation::LockExclusive)?;
    let current = root.join(THEME);
    let old = managed(&current)?;
    let key: String = ink.iter().flatten().map(|v| format!("{v:02x}")).collect();
    let mode = if moves { "loop" } else { "still" };
    let next = Path::new(STORE).join(format!("set-{VERSION}-{mode}-{key}"));
    let dest = root.join(&next);
    let sprites = geometry(&dir)?;
    if !dest.join("index.theme").is_file() {
        let tmp = dir.join("pending");
        if tmp.exists() {
            fs::remove_dir_all(&tmp)?;
        }
        build(&tmp, &sprites, moves, ink)?;
        fs::rename(tmp, dest)?;
    }
    let waiting = dir.join(NEXT);
    if staged {
        point(&waiting, &next, &dir)?;
        fs::write(root.join(RELOAD), [])?;
        return Ok(Change::Nothing);
    }
    if waiting.is_symlink() {
        fs::remove_file(&waiting)?;
    }
    let changed = old.as_ref() != Some(&next);
    if changed {
        point(&current, &next, &dir)?;
    }
    // Keep recent generations for readers crossing the rename, and every set
    // of another version: a rollback needs them.
    let ours = format!("set-{VERSION}-");
    let mut generations = Vec::new();
    for entry in fs::read_dir(&dir)? {
        let e = entry?;
        let name = e.file_name();
        if !e.file_type()?.is_dir() || !name.to_string_lossy().starts_with(&ours) {
            continue;
        }
        let rel = Path::new(STORE).join(name);
        if rel != next && Some(&rel) != old.as_ref() {
            generations.push((e.metadata()?.modified()?, e.path()));
        }
    }
    generations.sort();
    for (_, path) in generations
        .into_iter()
        .rev()
        .skip(if changed { 1 } else { 2 })
    {
        fs::remove_dir_all(path)?;
    }
    Ok(match old {
        Some(old) if old == next => Change::Nothing,
        Some(old) if still(&old) == still(&next) => Change::Motion,
        _ => Change::Images,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn distinct_names() {
        let mut seen = HashSet::new();
        for name in NAMES.split_ascii_whitespace() {
            assert!(seen.insert(name), "{name}");
            assert!(!name.contains('/'));
        }
        for required in [
            "default",
            "left_ptr",
            "dnd-ask",
            "all-resize",
            "left_ptr_watch",
            "xterm",
            "pointer",
            "zoom-in",
        ] {
            assert!(seen.contains(required));
        }
    }
}
