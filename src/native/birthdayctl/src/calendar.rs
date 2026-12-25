//! The event store of the calendar window and the lock screen, and its reminders. A file
//! from before may have more columns than this one makes; they all have a default.
use crate::Result;
use rusqlite::{Connection, Row, params};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    env, fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS events (
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    date TEXT NOT NULL,             -- YYYY-MM-DD
    time TEXT NOT NULL DEFAULT '',  -- HH:MM, or nothing for the whole day
    created_at INTEGER NOT NULL DEFAULT (unixepoch()),
    modified_at INTEGER NOT NULL DEFAULT (unixepoch())
);
CREATE INDEX IF NOT EXISTS events_by_date ON events(date);
";

// '' sorts first: all-day events lead their day.
const ORDER: &str = "ORDER BY date, time";

// All-day events have no minute of their own, so they are announced once the morning is up.
const ALL_DAY: &str = "08:00";
// A run after suspend still announces what the sleep crossed, but not a whole morning at once.
const GRACE_SECONDS: i64 = 30 * 60;

pub struct Event {
    pub id: String,
    pub date: String,
    pub time: String,
    pub title: String,
}

impl Event {
    fn read(row: &Row) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get(0)?,
            date: row.get(1)?,
            time: row.get(2)?,
            title: row.get(3)?,
        })
    }
}

fn home(var: &str, below: &str) -> PathBuf {
    match env::var_os(var).filter(|v| !v.is_empty()) {
        Some(dir) => dir.into(),
        None => PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(below),
    }
}

pub fn default_path() -> PathBuf {
    home("XDG_DATA_HOME", ".local/share").join("birthday/calendar.db")
}

pub fn fired_path() -> PathBuf {
    home("XDG_STATE_HOME", ".local/state").join("birthday/notified.json")
}

/// The calendar is nobody else's business.
fn tighten(path: &Path, mode: u32) {
    if let Ok(meta) = fs::metadata(path)
        && meta.permissions().mode() & 0o077 != 0
    {
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(mode));
    }
}

fn number(text: &str, longest: usize) -> Option<u32> {
    let plain = (1..=longest).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit());
    plain.then(|| text.parse().ok()).flatten()
}

/// "9:05" to "09:05", so that times sort as text. Empty is all day.
fn padded_time(text: &str) -> Result<String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(String::new());
    }
    let parsed = text.split_once(':').and_then(|(h, m)| {
        let hour = number(h, 2).filter(|h| *h < 24)?;
        let minute = number(m, 2).filter(|v| *v < 60 && m.len() == 2)?;
        Some(format!("{hour:02}:{minute:02}"))
    });
    parsed.ok_or_else(|| format!("time {text:?}: want HH:MM (24h) or empty").into())
}

fn padded_date(text: &str) -> Result<String> {
    let parts: Vec<_> = text.trim().split('-').collect();
    let parsed = match parts[..] {
        [y, m, d] if y.len() == 4 => (|| {
            let (year, month, day) = (number(y, 4)?, number(m, 2)?, number(d, 2)?);
            let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
            let days = match month {
                2 => 28 + u32::from(leap),
                4 | 6 | 9 | 11 => 30,
                1..=12 => 31,
                _ => 0,
            };
            (1..=days)
                .contains(&day)
                .then(|| format!("{year:04}-{month:02}-{day:02}"))
        })(),
        _ => None,
    };
    parsed.ok_or_else(|| format!("date {text:?}: want YYYY-MM-DD").into())
}

pub struct Calendar {
    db: Connection,
}

impl Calendar {
    pub fn open(path: &Path) -> Result<Self> {
        let dir = path.parent().ok_or("calendar has no folder")?;
        fs::create_dir_all(dir)?;
        tighten(dir, 0o700);
        let db = Connection::open(path)?;
        // The reminder runs every minute and may meet the calendar window at the file.
        db.busy_timeout(Duration::from_secs(5))?;
        let has_table = "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name = 'events')";
        if !db.query_row(has_table, [], |r| r.get::<_, bool>(0))? {
            db.pragma_update(None, "journal_mode", "wal")?;
            db.execute_batch(SCHEMA)?;
        }
        // The write-ahead log holds the same rows in two more files.
        for tail in ["", "-wal", "-shm"] {
            let mut name = path.as_os_str().to_owned();
            name.push(tail);
            tighten(Path::new(&name), 0o600);
        }
        Ok(Self { db })
    }

    fn select(&self, filter: &str, values: impl rusqlite::Params) -> Result<Vec<Event>> {
        let sql = format!("SELECT id, date, time, title FROM events WHERE {filter} {ORDER}");
        let mut found = self.db.prepare(&sql)?;
        let events = found.query_map(values, Event::read)?;
        Ok(events.collect::<rusqlite::Result<_>>()?)
    }

    pub fn today(&self) -> Result<Vec<Event>> {
        self.select("date = date('now', 'localtime')", [])
    }

    pub fn range(&self, start: &str, end: &str) -> Result<Vec<Event>> {
        let days = params![padded_date(start)?, padded_date(end)?];
        self.select("date BETWEEN ?1 AND ?2", days)
    }

    pub fn add(&self, date: &str, time: &str, title: &str) -> Result<String> {
        let (date, time) = (padded_date(date)?, padded_time(time)?);
        let sql = "INSERT INTO events (id, date, time, title)
                   VALUES (lower(hex(randomblob(9))), ?1, ?2, ?3) RETURNING id";
        Ok(self
            .db
            .query_row(sql, params![date, time, title], |r| r.get(0))?)
    }

    pub fn update(&self, id: &str, title: &str, time: &str) -> Result<usize> {
        let sql =
            "UPDATE events SET title = ?2, time = ?3, modified_at = unixepoch() WHERE id = ?1";
        Ok(self
            .db
            .execute(sql, params![id, title, padded_time(time)?])?)
    }

    pub fn delete(&self, id: &str) -> Result<usize> {
        Ok(self.db.execute("DELETE FROM events WHERE id = ?1", [id])?)
    }

    /// What is due at `now`. SQLite does the clock work, daylight saving included. An event
    /// written after its own minute was never pending, so it is not announced late.
    fn due(&self, now: i64) -> Result<Vec<Event>> {
        self.select(
            "date BETWEEN date(?1 - ?2, 'unixepoch', 'localtime') AND date(?1, 'unixepoch', 'localtime')
             AND id != '' AND title != ''
             AND CASE time
               WHEN '' THEN date = date(?1, 'unixepoch', 'localtime')
                 AND strftime('%H:%M', ?1, 'unixepoch', 'localtime') >= ?3
               ELSE ?1 - unixepoch(date || ' ' || time, 'utc') BETWEEN 0 AND ?2
                 AND max(created_at, modified_at) < unixepoch(date || ' ' || time, 'utc') + 60
             END",
            params![now, GRACE_SECONDS, ALL_DAY],
        )
    }

    fn now(&self) -> Result<i64> {
        Ok(self.db.query_row("SELECT unixepoch()", [], |r| r.get(0))?)
    }

    fn week_before(&self, now: i64) -> Result<String> {
        let sql = "SELECT date(?1, 'unixepoch', 'localtime', '-7 days')";
        Ok(self.db.query_row(sql, [now], |r| r.get(0))?)
    }
}

/// False when it did not reach the notification server: the journal says so, and it stays due.
pub fn send(body: &str) -> bool {
    let words = ["-a", "birthday", "-i", "x-office-calendar", "Calendar"];
    match Command::new("notify-send").args(words).arg(body).status() {
        Ok(status) if status.success() => true,
        Ok(status) => {
            eprintln!("notify-send: {status}");
            false
        }
        Err(error) => {
            eprintln!("notify-send: {error}");
            false
        }
    }
}

/// Announce what is due and has not been announced, and remember it for a week.
pub fn notify(
    store: &Calendar,
    fired_file: &Path,
    now: Option<i64>,
    mut tell: impl FnMut(&str) -> bool,
) -> Result<()> {
    if let Some(dir) = fired_file.parent() {
        tighten(dir, 0o700);
    }
    tighten(fired_file, 0o600);
    let now = now.map_or_else(|| store.now(), Ok)?;
    let due = store.due(now)?;
    if due.is_empty() {
        return Ok(());
    }
    let saved = fs::read(fired_file).ok();
    let saved: Value = saved
        .and_then(|raw| serde_json::from_slice(&raw).ok())
        .unwrap_or_default();
    let mut fired: BTreeSet<String> = saved["fired"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|key| key.as_str().map(str::to_owned))
        .collect();
    let before = fired.len();
    for event in due {
        let key = format!("{}:{}", event.date, event.id);
        let when = if event.time.is_empty() {
            "Today"
        } else {
            &event.time
        };
        // At login the timer can run before the shell serves notifications.
        if !fired.contains(&key) && tell(&format!("{when} — {}", event.title)) {
            fired.insert(key);
        }
    }
    if fired.len() == before {
        return Ok(());
    }
    // Keys start with their date, so the old ones sort before last week's.
    let kept = fired.split_off(&store.week_before(now)?);
    if let Some(dir) = fired_file.parent() {
        fs::create_dir_all(dir)?;
    }
    let staged = fired_file.with_extension("json.new");
    fs::write(&staged, json!({ "fired": kept }).to_string())?;
    fs::set_permissions(&staged, fs::Permissions::from_mode(0o600))?;
    Ok(fs::rename(staged, fired_file)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> (tempfile::TempDir, Calendar) {
        let dir = tempfile::tempdir().unwrap();
        let store = Calendar::open(&dir.path().join("c/calendar.db")).unwrap();
        (dir, store)
    }

    /// The moment of a local date and time, and an event written `ahead` seconds before it.
    fn event(store: &Calendar, date: &str, time: &str, title: &str, ahead: i64) -> i64 {
        let id = store.add(date, time, title).unwrap();
        let sql = "SELECT unixepoch(?1 || ' ' || ?2, 'utc')";
        let at: i64 = store
            .db
            .query_row(sql, [date, time], |r| r.get(0))
            .unwrap_or(0);
        let sql = "UPDATE events SET created_at = ?2, modified_at = ?2 WHERE id = ?1";
        store.db.execute(sql, params![id, at - ahead]).unwrap();
        at
    }

    fn told(store: &Calendar, fired: &Path, now: i64) -> Vec<String> {
        let mut said = vec![];
        notify(store, fired, Some(now), |body| {
            said.push(body.to_owned());
            true
        })
        .unwrap();
        said
    }

    #[test]
    fn dates_and_times_are_padded_or_refused() {
        assert_eq!(padded_time(" 9:05 ").unwrap(), "09:05");
        assert_eq!(padded_time("").unwrap(), "");
        for bad in ["24:00", "9:5", "9", "09:60", "+9:05", "9:05:00"] {
            assert!(padded_time(bad).is_err(), "{bad}");
        }
        assert_eq!(padded_date("2026-3-7").unwrap(), "2026-03-07");
        assert_eq!(padded_date("2028-02-29").unwrap(), "2028-02-29");
        for bad in [
            "2026-02-29",
            "2026-13-01",
            "26-01-01",
            "2026-04-31",
            "today",
        ] {
            assert!(padded_date(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn events_are_listed_changed_and_deleted() {
        let (_dir, store) = store();
        let id = store.add("2026-12-24", "9:00", "early").unwrap();
        store.add("2026-12-24", "10:00", "late").unwrap();
        store.add("2026-12-24", "", "all day").unwrap();
        store.add("2027-01-01", "", "elsewhere").unwrap();
        let titles = || -> Vec<String> {
            let day = store.range("2026-12-24", "2026-12-31").unwrap();
            day.into_iter().map(|e| e.title).collect()
        };
        assert_eq!(titles(), ["all day", "early", "late"]);
        assert_eq!(store.update(&id, "'); DROP TABLE", "11:00").unwrap(), 1);
        assert_eq!(titles(), ["all day", "late", "'); DROP TABLE"]);
        assert_eq!(store.delete(&id).unwrap(), 1);
        assert_eq!(store.delete(&id).unwrap(), 0);
        assert!(store.update("nobody", "x", "").unwrap() == 0);
        assert!(store.add("2026-12-24", "25:00", "x").is_err());
    }

    #[test]
    fn a_reminder_comes_once_and_not_long_after() {
        let (dir, store) = store();
        let fired = dir.path().join("s/notified.json");
        let at = event(&store, "2026-06-10", "15:00", "door", 3600);
        assert!(told(&store, &fired, at - 1).is_empty());
        assert_eq!(told(&store, &fired, at), ["15:00 — door"]);
        assert!(told(&store, &fired, at + 60).is_empty());
        let mode = fs::metadata(&fired).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        // What suspend crossed, up to half an hour, over midnight too.
        let at = event(&store, "2026-06-10", "23:50", "night", 3600);
        assert_eq!(told(&store, &fired, at + 1800), ["23:50 — night"]);
        let at = event(&store, "2026-06-11", "12:00", "missed", 3600);
        assert!(told(&store, &fired, at + 1801).is_empty());
    }

    #[test]
    fn an_event_written_late_stays_quiet() {
        let (dir, store) = store();
        let at = event(&store, "2026-06-10", "15:00", "too late", -60);
        assert!(told(&store, &dir.path().join("n.json"), at + 90).is_empty());
    }

    #[test]
    fn all_day_events_wait_for_the_morning() {
        let (dir, store) = store();
        let fired = dir.path().join("n.json");
        store.add("2026-06-10", "", "birthday").unwrap();
        let eight = event(&store, "2026-06-10", "08:00", "x", -120);
        assert!(told(&store, &fired, eight - 60).is_empty());
        assert_eq!(told(&store, &fired, eight), ["Today — birthday"]);
    }

    #[test]
    fn a_reminder_nobody_received_stays_due() {
        let (dir, store) = store();
        let fired = dir.path().join("n.json");
        let at = event(&store, "2026-06-10", "15:00", "door", 3600);
        notify(&store, &fired, Some(at), |_| false).unwrap();
        assert!(!fired.exists());
        assert_eq!(told(&store, &fired, at + 60), ["15:00 — door"]);
    }

    #[test]
    fn last_months_reminders_are_forgotten() {
        let (dir, store) = store();
        let fired = dir.path().join("n.json");
        fs::write(&fired, r#"{"fired":["2026-01-01:old","2026-06-09:new"]}"#).unwrap();
        let at = event(&store, "2026-06-10", "15:00", "door", 3600);
        told(&store, &fired, at);
        let text = fs::read_to_string(&fired).unwrap();
        assert!(!text.contains("old") && text.contains("new"));
    }

    #[test]
    fn the_calendar_is_for_its_owner_only() {
        let (dir, _store) = store();
        let mode = |p: &str| {
            let meta = fs::metadata(dir.path().join(p)).unwrap();
            meta.permissions().mode() & 0o777
        };
        assert_eq!(mode("c"), 0o700);
        assert_eq!(mode("c/calendar.db"), 0o600);
    }
}
