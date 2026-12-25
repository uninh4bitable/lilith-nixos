//! The programs there are, and the search among them.
use crate::host::Host;
use crate::theme;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Clone, Default)]
pub struct Entry {
    pub name: String,
    pub exec: String,
    words: String,
    kinds: String,
    class: String,
    terminal: bool,
}

#[derive(Default)]
pub struct Apps {
    pub list: Vec<Entry>,
    pub genre: usize,
    favourites: HashSet<String>,
    /// The directories, where they really are, and when they changed.
    read: Vec<(PathBuf, Option<PathBuf>, Option<SystemTime>)>,
}

/// The first that matches: what names a program comes before what half the desktop carries.
pub const GENRES: [(&str, &[&str]); 8] = [
    ("*", &[]),
    ("games", &["Game", "ActionGame", "StrategyGame", "Emulator"]),
    (
        "dev",
        &["Development", "IDE", "Building", "Debugger", "TextEditor"],
    ),
    (
        "graphics",
        &[
            "Graphics",
            "2DGraphics",
            "3DGraphics",
            "RasterGraphics",
            "VectorGraphics",
            "Photography",
        ],
    ),
    (
        "media",
        &[
            "AudioVideo",
            "Audio",
            "Video",
            "Player",
            "Recorder",
            "TV",
            "Music",
        ],
    ),
    (
        "net",
        &[
            "Network",
            "WebBrowser",
            "Email",
            "Chat",
            "InstantMessaging",
            "P2P",
            "FileTransfer",
        ],
    ),
    (
        "sys",
        &[
            "System",
            "Settings",
            "Monitor",
            "Security",
            "HardwareSettings",
            "DesktopSettings",
        ],
    ),
    (
        "util",
        &[
            "Utility",
            "FileManager",
            "FileTools",
            "TerminalEmulator",
            "Archiving",
            "Calculator",
        ],
    ),
];

fn genre(kinds: &str) -> usize {
    (1..GENRES.len())
        .find(|g| kinds.split(';').any(|k| GENRES[*g].1.contains(&k)))
        .unwrap_or(0)
}

fn roots() -> Vec<PathBuf> {
    let shared = std::env::var("XDG_DATA_DIRS")
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or("/usr/local/share:/usr/share".into());
    std::iter::once(theme::xdg("XDG_DATA_HOME", ".local/share"))
        .chain(shared.split(':').map(PathBuf::from))
        .map(|d| d.join("applications"))
        .collect()
}

fn walk(dir: &Path, prefix: &str, found: &mut Vec<(String, PathBuf)>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let (path, name) = (
            entry.path(),
            entry.file_name().to_string_lossy().into_owned(),
        );
        if path.is_dir() {
            walk(&path, &format!("{prefix}{name}-"), found);
        } else if name.ends_with(".desktop") {
            found.push((format!("{prefix}{name}"), path));
        }
    }
}

/// The command without its field codes. They stand for files that a launcher does not have.
fn command(exec: &str) -> String {
    let (mut out, mut chars) = (String::new(), exec.chars());
    while let Some(c) = chars.next() {
        match c {
            '%' => {
                if chars.next() == Some('%') {
                    out.push('%');
                }
            }
            _ => out.push(c),
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// What a favourite is known by: its command, without the hash and the version of a package in the Nix
/// store, which are others after every update.
fn mark(exec: &str) -> String {
    const STORE: &str = "/nix/store/";
    let (mut out, mut rest) = (String::new(), exec);
    while let Some((before, after)) = rest.split_once(STORE) {
        out.push_str(before);
        let end = after.find('/').unwrap_or(after.len());
        let name = after[..end].split_once('-').map_or("", |n| n.1);
        let digit = |i: usize| name[i + 1..].starts_with(|c: char| c.is_ascii_digit());
        let version = name.match_indices('-').find(|(i, _)| digit(*i));
        out.push_str(&name[..version.map_or(name.len(), |v| v.0)]);
        rest = &after[end..];
    }
    out + rest
}

fn parse(text: &str) -> Option<Entry> {
    let mut keys: HashMap<&str, &str> = HashMap::new();
    let mut ours = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            ours = line == "[Desktop Entry]";
        } else if ours && let Some((k, v)) = line.split_once('=') {
            keys.entry(k.trim()).or_insert(v.trim());
        }
    }
    let on = |k: &str| keys.get(k).is_some_and(|v| v.eq_ignore_ascii_case("true"));
    if keys.get("Type").is_some_and(|t| *t != "Application") || on("NoDisplay") || on("Hidden") {
        return None;
    }
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let here = |k: &str| {
        keys.get(k).map(|v| {
            v.split(';')
                .any(|d| !d.is_empty() && desktop.split(':').any(|h| h == d))
        })
    };
    if here("OnlyShowIn") == Some(false) || here("NotShowIn") == Some(true) {
        return None;
    }
    if let Some(program) = keys.get("TryExec").filter(|v| !v.is_empty()) {
        let there = |p: &Path| p.is_file();
        let path = std::env::var_os("PATH").unwrap_or_default();
        if !(program.starts_with('/') && there(Path::new(program))
            || std::env::split_paths(&path).any(|d| there(&d.join(program))))
        {
            return None;
        }
    }
    let exec = command(keys.get("Exec")?);
    let name = keys.get("Name").filter(|n| !n.is_empty())?;
    (!exec.is_empty()).then(|| Entry {
        name: name.to_string(),
        exec,
        words: format!(
            "{};{}",
            keys.get("Keywords").unwrap_or(&""),
            keys.get("GenericName").unwrap_or(&"")
        ),
        kinds: keys.get("Categories").unwrap_or(&"").to_string(),
        class: keys.get("StartupWMClass").unwrap_or(&"").to_string(),
        terminal: on("Terminal"),
    })
}

/// Lower case, without the marks over the letters.
fn plain(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            c => c,
        })
        .collect()
}

fn loose(name: &str, q: &str) -> i32 {
    let (name, q): (Vec<char>, Vec<char>) = (name.chars().collect(), q.chars().collect());
    if q.len() < 3 || name.len() < q.len() {
        return 0;
    }
    let (mut at, mut first, mut last, mut run, mut best, mut starts) = (0, None, 0, 0, 0, 0);
    for (i, c) in name.iter().enumerate() {
        if at < q.len() && *c == q[at] {
            first.get_or_insert(i);
            last = i;
            run += 1;
            best = best.max(run);
            if i == 0 || " -_./".contains(name[i - 1]) {
                starts += 5;
            }
            at += 1;
        } else {
            run = 0;
        }
    }
    let span = last as i32 - first.unwrap_or(0) as i32 + 1;
    if at < q.len() || span > q.len() as i32 * 3 {
        0
    } else {
        q.len() as i32 * 10 + best * 5 + starts - (span - q.len() as i32) * 2
    }
}

impl Entry {
    fn score(&self, q: &str, favourite: bool) -> i32 {
        let name = plain(&self.name);
        let initials: String = name
            .split([' ', '-', '_', '.', '/'])
            .filter_map(|w| w.chars().next())
            .collect();
        let base = if name == q {
            1000
        } else if name.starts_with(q) {
            500
        } else if let Some(at) = name.find(q) {
            300 - at.min(100) as i32
        } else if initials.len() > 1 && initials == q {
            250
        } else if plain(&self.exec).contains(q) {
            150
        } else if plain(&self.class).contains(q) {
            120
        } else if plain(&self.words).contains(q) {
            80
        } else if plain(&self.kinds).contains(q) {
            50
        } else {
            loose(&name, q).min(40)
        };
        if base > 0 && favourite {
            base + 200
        } else {
            base
        }
    }
}

impl Apps {
    pub fn refresh(&mut self) {
        let store = theme::read_json(&theme::state().join("launcher.json"));
        self.favourites = store["favorites"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(mark)
            .collect();
        self.genre = 0;
        // Reading the entries again only when a directory of them changed. In the Nix store none ever
        // does and all have the same date: there the link leads to another one.
        let read: Vec<_> = roots()
            .into_iter()
            .map(|d| {
                let changed = d.metadata().and_then(|m| m.modified()).ok();
                (d.clone(), d.canonicalize().ok(), changed)
            })
            .collect();
        if read == self.read && !self.list.is_empty() {
            return;
        }
        let (mut seen, mut list) = (HashSet::new(), vec![]);
        for (dir, ..) in &read {
            let mut found = vec![];
            walk(dir, "", &mut found);
            for (id, path) in found {
                // The user's own file hides the system's, even to say that it is not to be shown.
                if seen.insert(id)
                    && let Some(entry) = std::fs::read(&path)
                        .ok()
                        .and_then(|b| parse(&String::from_utf8_lossy(&b)))
                {
                    list.push(entry);
                }
            }
        }
        list.sort_by_cached_key(|e| plain(&e.name));
        list.dedup_by(|a, b| a.name == b.name && a.exec == b.exec);
        (self.list, self.read) = (list, read);
    }

    pub fn favourite(&self, i: usize) -> bool {
        self.favourites.contains(&mark(&self.list[i].exec))
    }

    pub fn find(&self, query: &str) -> Vec<usize> {
        let q = plain(query.trim());
        let mut found: Vec<(i32, usize)> = (0..self.list.len())
            .filter(|i| self.genre == 0 || genre(&self.list[*i].kinds) == self.genre)
            .filter_map(|i| {
                let favourite = self.favourite(i);
                let score = if q.is_empty() {
                    1 + i32::from(favourite)
                } else {
                    self.list[i].score(&q, favourite)
                };
                (score > 0).then_some((-score, i))
            })
            .collect();
        found.sort();
        found.into_iter().map(|f| f.1).collect()
    }

    pub fn flip_favourite(&mut self, i: usize) {
        let exec = mark(&self.list[i].exec);
        if !self.favourites.remove(&exec) {
            self.favourites.insert(exec);
        }
        let path = theme::state().join("launcher.json");
        let mut store = theme::read_json(&path);
        if !store.is_object() {
            store = serde_json::json!({});
        }
        let mut names: Vec<_> = self.favourites.iter().cloned().collect();
        names.sort();
        store["favorites"] = names.into();
        let _ = theme::write(&path, store.to_string().as_bytes());
    }

    pub fn launch(&self, i: usize, host: &mut Host) {
        let entry = &self.list[i];
        if !entry.terminal {
            return host.spawn(&entry.exec);
        }
        let quoted = entry.exec.replace('\'', "'\\''");
        host.spawn(&format!("exec ghostty -e sh -c '{quoted}'"));
    }
}

#[cfg(test)]
mod tests {
    use super::mark;

    #[test]
    fn a_favourite_outlives_an_update() {
        let hash = "z7mqj5wjpniq48psybi9zrknlxx5bmip";
        let of = |version: &str| format!("\"/nix/store/{hash}-a-b{version}/bin/.a-wrapped\" --x");
        assert_eq!(mark(&of("-0.24.0")), "\"a-b/bin/.a-wrapped\" --x");
        assert_eq!(mark(&of("-0.24.0")), mark(&of("-1.0")));
        assert_eq!(mark(&mark(&of(""))), mark(&of("-2")));
        assert_eq!(mark("firefox --new-window"), "firefox --new-window");
    }
}
