//! Storage and timer logic. Nothing here reads the clock: callers pass `now`
//! (unix seconds) and `today` (YYYY-MM-DD), so every rule can be tested.
//!
//! The timer is never a counter in memory. Starting writes a segment with no
//! end; stopping fills the end in. A crash therefore cannot lose time.

use crate::t;
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use std::path::Path;

pub type Res<T> = Result<T, String>;

/// Silence longer than this while a timer runs means the app was closed or the
/// computer slept, and the user is asked whether that time counts.
pub const GAP_SECONDS: i64 = 180;
/// Minutes without keyboard or mouse before asking, unless set otherwise.
const IDLE_MINUTES: i64 = 10;
pub const DAY_SECONDS: i64 = 86_400;
const COLOR_SLOTS: i64 = 7;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS projects(
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL UNIQUE COLLATE NOCASE,
  color INTEGER,
  archived INTEGER NOT NULL DEFAULT 0);
CREATE TABLE IF NOT EXISTS tasks(
  id INTEGER PRIMARY KEY,
  project_id INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  name TEXT NOT NULL COLLATE NOCASE,
  archived INTEGER NOT NULL DEFAULT 0,
  UNIQUE(project_id, name));
CREATE TABLE IF NOT EXISTS lines(
  id INTEGER PRIMARY KEY,
  day TEXT NOT NULL,
  position INTEGER NOT NULL,
  project_id INTEGER REFERENCES projects(id),
  task_id INTEGER REFERENCES tasks(id),
  note TEXT NOT NULL DEFAULT '',
  adjust INTEGER NOT NULL DEFAULT 0,
  UNIQUE(day, position));
CREATE TABLE IF NOT EXISTS segments(
  id INTEGER PRIMARY KEY,
  line_id INTEGER NOT NULL REFERENCES lines(id) ON DELETE CASCADE,
  start INTEGER NOT NULL,
  end INTEGER);
CREATE INDEX IF NOT EXISTS segments_line ON segments(line_id);
CREATE UNIQUE INDEX IF NOT EXISTS one_running ON segments((end IS NULL)) WHERE end IS NULL;
CREATE TABLE IF NOT EXISTS breaks(
  id INTEGER PRIMARY KEY,
  day TEXT NOT NULL,
  line_id INTEGER REFERENCES lines(id) ON DELETE SET NULL,
  start INTEGER NOT NULL,
  end INTEGER);
CREATE UNIQUE INDEX IF NOT EXISTS one_break ON breaks((end IS NULL)) WHERE end IS NULL;
CREATE TABLE IF NOT EXISTS days(
  day TEXT PRIMARY KEY,
  work_start TEXT,
  break_adjust INTEGER NOT NULL DEFAULT 0);
CREATE TABLE IF NOT EXISTS settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);
PRAGMA user_version = 1;
";

/// Closed segments plus manual correction. A running segment is added live.
const LINE_SECONDS: &str = "(l.adjust + COALESCE((SELECT SUM(s.end - s.start) FROM segments s \
     WHERE s.line_id = l.id AND s.end IS NOT NULL), 0))";

#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Running {
    pub line_id: i64,
    pub day: String,
    pub position: i64,
    pub start: i64,
    /// Time on this row before the current stretch.
    pub seconds: i64,
    pub project: String,
    pub task: String,
}

/// Today's most recently timed row, offered as one-click "Continue".
#[derive(Serialize, Debug, PartialEq)]
pub struct Last {
    pub position: i64,
    pub project: String,
    pub task: String,
}

#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct OpenBreak {
    pub line_id: Option<i64>,
    pub day: String,
    pub start: i64,
}

#[derive(Serialize, Deserialize, Debug, PartialEq, Clone)]
pub struct Gap {
    pub start: i64,
    pub end: i64,
    /// Stint was running, but nobody used the keyboard or mouse.
    #[serde(default)]
    pub idle: bool,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AppState {
    pub now: i64,
    pub today: String,
    pub running: Option<Running>,
    pub on_break: Option<OpenBreak>,
    pub gap: Option<Gap>,
    pub last: Option<Last>,
    pub prefill: bool,
    /// Minutes without input before asking, 0 for never; none if this system can't tell.
    pub idle_minutes: Option<i64>,
    /// "en" or "de"; none until the first launch has picked one.
    pub lang: Option<String>,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Line {
    pub id: i64,
    pub position: i64,
    pub project_id: Option<i64>,
    pub task_id: Option<i64>,
    pub note: String,
    pub seconds: i64,
    /// All time ever recorded on this task, this line included.
    pub task_total: i64,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Segment {
    pub line_id: i64,
    pub start: i64,
    pub end: Option<i64>,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Day {
    pub day: String,
    pub lines: Vec<Line>,
    pub segments: Vec<Segment>,
    pub breaks: Vec<Segment>,
    pub break_adjust: i64,
    pub work_start: Option<String>,
}

#[derive(Serialize, Debug)]
pub struct Task {
    pub id: i64,
    pub name: String,
    pub archived: bool,
    pub seconds: i64,
}

#[derive(Serialize, Debug)]
pub struct Project {
    pub id: i64,
    pub name: String,
    pub color: Option<i64>,
    pub archived: bool,
    pub seconds: i64,
    pub tasks: Vec<Task>,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub id: i64,
    pub day: String,
    pub project_id: Option<i64>,
    pub project: String,
    pub color: Option<i64>,
    pub task_id: Option<i64>,
    pub task: String,
    pub note: String,
    pub seconds: i64,
    pub first_start: Option<i64>,
    pub last_end: Option<i64>,
    pub running: bool,
}

/// Row contents to write when importing.
pub struct NewLine<'a> {
    pub day: &'a str,
    pub project_id: Option<i64>,
    pub task_id: Option<i64>,
    pub note: &'a str,
    pub seconds: i64,
    pub span: Option<(i64, i64)>,
}

pub struct Db {
    pub conn: Connection,
}

fn e(err: rusqlite::Error) -> String {
    t!("The database reported a problem: {err}", "Die Datenbank meldet ein Problem: {err}")
}

fn clean_name(name: &str) -> Res<String> {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() {
        return Err(t!("Enter a name.", "Gib einen Namen ein."));
    }
    Ok(name)
}

impl Db {
    pub fn open(path: &Path) -> Res<Self> {
        let conn = Connection::open(path).map_err(e)?;
        conn.pragma_update(None, "journal_mode", "WAL").map_err(e)?;
        Self::init(conn)
    }

    #[cfg(test)]
    pub fn memory() -> Self {
        Self::init(Connection::open_in_memory().unwrap()).unwrap()
    }

    fn init(conn: Connection) -> Res<Self> {
        conn.pragma_update(None, "foreign_keys", "ON").map_err(e)?;
        conn.execute_batch(SCHEMA).map_err(e)?;
        Ok(Self { conn })
    }

    /// Runs `f` atomically: an error leaves the database as it was.
    pub fn atomic<T>(&mut self, f: impl FnOnce(&Self) -> Res<T>) -> Res<T> {
        self.conn.execute_batch("BEGIN IMMEDIATE").map_err(e)?;
        match f(self) {
            Ok(v) => {
                self.conn.execute_batch("COMMIT").map_err(e)?;
                Ok(v)
            }
            Err(err) => {
                let _ = self.conn.execute_batch("ROLLBACK");
                Err(err)
            }
        }
    }

    // ---- settings ----

    pub fn setting(&self, key: &str) -> Res<Option<String>> {
        self.conn
            .query_row("SELECT value FROM settings WHERE key = ?", [key], |r| r.get(0))
            .optional()
            .map_err(e)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Res<()> {
        self.conn
            .execute(
                "INSERT INTO settings VALUES(?1, ?2) ON CONFLICT(key) DO UPDATE SET value = ?2",
                [key, value],
            )
            .map_err(e)?;
        Ok(())
    }

    fn clear_setting(&self, key: &str) -> Res<()> {
        self.conn.execute("DELETE FROM settings WHERE key = ?", [key]).map_err(e)?;
        Ok(())
    }

    // ---- state ----

    pub fn running(&self) -> Res<Option<Running>> {
        self.conn
            .query_row(
                &format!("SELECT l.id, l.day, l.position, s.start, COALESCE(p.name, ''), COALESCE(t.name, ''), {LINE_SECONDS}
                 FROM segments s JOIN lines l ON l.id = s.line_id
                 LEFT JOIN projects p ON p.id = l.project_id LEFT JOIN tasks t ON t.id = l.task_id
                 WHERE s.end IS NULL"),
                [],
                |r| {
                    Ok(Running { line_id: r.get(0)?, day: r.get(1)?, position: r.get(2)?, start: r.get(3)?, seconds: r.get(6)?, project: r.get(4)?, task: r.get(5)? })
                },
            )
            .optional()
            .map_err(e)
    }

    fn last(&self, today: &str) -> Res<Option<Last>> {
        self.conn
            .query_row(
                "SELECT l.position, COALESCE(p.name, ''), COALESCE(t.name, '')
                 FROM segments s JOIN lines l ON l.id = s.line_id
                 LEFT JOIN projects p ON p.id = l.project_id LEFT JOIN tasks t ON t.id = l.task_id
                 WHERE l.day = ? AND s.end IS NOT NULL ORDER BY s.end DESC LIMIT 1",
                [today],
                |r| Ok(Last { position: r.get(0)?, project: r.get(1)?, task: r.get(2)? }),
            )
            .optional()
            .map_err(e)
    }

    pub fn open_break(&self) -> Res<Option<OpenBreak>> {
        self.conn
            .query_row("SELECT line_id, day, start FROM breaks WHERE end IS NULL", [], |r| {
                Ok(OpenBreak { line_id: r.get(0)?, day: r.get(1)?, start: r.get(2)? })
            })
            .optional()
            .map_err(e)
    }

    fn idle_minutes(&self) -> Res<i64> {
        Ok(self.setting("idle")?.and_then(|v| v.parse().ok()).unwrap_or(IDLE_MINUTES))
    }

    fn set_gap(&self, gap: Gap) -> Res<()> {
        self.set_setting("gap", &serde_json::to_string(&gap).unwrap())
    }

    pub fn gap(&self) -> Res<Option<Gap>> {
        Ok(self.setting("gap")?.and_then(|v| serde_json::from_str(&v).ok()))
    }

    pub fn state(&self, now: i64, today: &str) -> Res<AppState> {
        Ok(AppState {
            now,
            today: today.into(),
            running: self.running()?,
            on_break: self.open_break()?,
            gap: self.gap()?,
            last: self.last(today)?,
            prefill: self.setting("prefill")?.as_deref() != Some("0"),
            idle_minutes: if crate::idle::supported() { Some(self.idle_minutes()?) } else { None },
            lang: self.setting("lang")?,
        })
    }

    // ---- timer ----

    fn close_open(&self, now: i64) -> Res<()> {
        for table in ["segments", "breaks"] {
            // If the clock was moved back, end no earlier than the start.
            self.conn
                .execute(&format!("UPDATE {table} SET end = MAX(start, ?) WHERE end IS NULL"), [now])
                .map_err(e)?;
            self.conn
                .execute(&format!("DELETE FROM {table} WHERE end = start"), [])
                .map_err(e)?;
        }
        self.clear_setting("gap")
    }

    fn begin(&self, line_id: i64, now: i64) -> Res<()> {
        self.close_open(now)?;
        self.conn
            .execute("INSERT INTO segments(line_id, start) VALUES(?, ?)", [line_id, now])
            .map_err(e)?;
        self.set_setting("last_seen", &now.to_string())
    }

    pub fn start(&self, day: &str, position: i64, now: i64, today: &str) -> Res<()> {
        if day != today {
            return Err(t!("The timer only runs on today's sheet. For other days, type the time in.", "Die Uhr läuft nur auf dem heutigen Blatt. Trag die Zeit für andere Tage von Hand ein."));
        }
        let line = self.ensure_line(day, position)?;
        if self.running()?.is_some_and(|r| r.line_id == line) {
            return Ok(());
        }
        self.begin(line, now)
    }

    pub fn pause(&self, now: i64) -> Res<()> {
        let Some(run) = self.running()? else { return Ok(()) };
        self.close_open(now)?;
        self.conn
            .execute(
                "INSERT INTO breaks(day, line_id, start) VALUES(?, ?, ?)",
                params![run.day, run.line_id, now],
            )
            .map_err(e)?;
        self.set_setting("last_seen", &now.to_string())
    }

    pub fn resume(&self, now: i64) -> Res<()> {
        match self.open_break()?.and_then(|b| b.line_id) {
            Some(line) => self.begin(line, now),
            None => self.close_open(now),
        }
    }

    pub fn stop(&self, now: i64) -> Res<()> {
        self.close_open(now)
    }

    /// Called at launch and every few seconds. Returns true when something the
    /// interface shows has changed.
    pub fn heartbeat(&self, now: i64, today: &str, idle: Option<i64>) -> Res<bool> {
        let last: Option<i64> = self.setting("last_seen")?.and_then(|v| v.parse().ok());
        self.set_setting("last_seen", &now.to_string())?;
        let Some(last) = last else { return Ok(false) };
        if now - last <= GAP_SECONDS {
            return self.check_idle(now, idle);
        }
        if let Some(run) = self.running()? {
            let (start, idle) = match self.gap()? {
                Some(g) => (g.start, g.idle),
                None => (last.max(run.start), false),
            };
            self.set_gap(Gap { start, end: now, idle })?;
            return Ok(true);
        }
        if self.open_break()?.is_some_and(|b| b.day != today) {
            // The app was closed during a break and opened on another day.
            self.close_open(last)?;
        }
        Ok(true)
    }

    /// Notes the time without keyboard or mouse. It grows until the user is back.
    fn check_idle(&self, now: i64, idle: Option<i64>) -> Res<bool> {
        let (Some(idle), Some(run)) = (idle, self.running()?) else { return Ok(false) };
        let since = (now - idle).max(run.start);
        let start = match self.gap()? {
            Some(g) if g.idle && since <= g.end => g.start,
            Some(_) => return Ok(false),
            None => {
                let minutes = self.idle_minutes()?;
                if minutes == 0 || now - since < minutes * 60 {
                    return Ok(false);
                }
                since
            }
        };
        self.set_gap(Gap { start, end: now, idle: true })?;
        Ok(true)
    }

    pub fn resolve_gap(&self, keep: bool, now: i64, today: &str) -> Res<()> {
        let (Some(gap), Some(run)) = (self.gap()?, self.running()?) else {
            return self.clear_setting("gap");
        };
        if !keep {
            self.close_open(gap.start)?;
            if run.day == today {
                self.begin(run.line_id, gap.end.min(now))?;
                self.set_setting("last_seen", &now.to_string())?;
            }
        }
        self.clear_setting("gap")
    }

    // ---- day sheet ----

    fn ensure_line(&self, day: &str, position: i64) -> Res<i64> {
        self.conn
            .execute("INSERT OR IGNORE INTO lines(day, position) VALUES(?, ?)", params![day, position])
            .map_err(e)?;
        self.conn
            .query_row("SELECT id FROM lines WHERE day = ? AND position = ?", params![day, position], |r| r.get(0))
            .map_err(e)
    }

    pub fn day(&self, day: &str) -> Res<Day> {
        let lines = self.all(
            &format!(
                "SELECT l.id, l.position, l.project_id, l.task_id, l.note, {LINE_SECONDS},
                   CASE WHEN l.task_id IS NULL THEN 0 ELSE
                     (SELECT SUM(x.adjust) FROM lines x WHERE x.task_id = l.task_id) +
                     COALESCE((SELECT SUM(s.end - s.start) FROM segments s JOIN lines x ON x.id = s.line_id
                               WHERE x.task_id = l.task_id AND s.end IS NOT NULL), 0) END
                 FROM lines l WHERE l.day = ? ORDER BY l.position"
            ),
            [day],
            |r| {
                Ok(Line {
                    id: r.get(0)?,
                    position: r.get(1)?,
                    project_id: r.get(2)?,
                    task_id: r.get(3)?,
                    note: r.get(4)?,
                    seconds: r.get(5)?,
                    task_total: r.get(6)?,
                })
            },
        )?;
        let segment = |r: &Row| Ok(Segment { line_id: r.get(0)?, start: r.get(1)?, end: r.get(2)? });
        let segments = self.all(
            "SELECT s.line_id, s.start, s.end FROM segments s JOIN lines l ON l.id = s.line_id
             WHERE l.day = ? ORDER BY s.start",
            [day],
            segment,
        )?;
        let breaks = self.all(
            "SELECT COALESCE(line_id, 0), start, end FROM breaks WHERE day = ? ORDER BY start",
            [day],
            segment,
        )?;
        let (work_start, break_adjust) = self
            .conn
            .query_row("SELECT work_start, break_adjust FROM days WHERE day = ?", [day], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()
            .map_err(e)?
            .unwrap_or((None, 0));
        Ok(Day { day: day.into(), lines, segments, breaks, break_adjust, work_start })
    }

    pub fn set_line(
        &self,
        day: &str,
        position: i64,
        project_id: Option<i64>,
        task_id: Option<i64>,
        note: &str,
    ) -> Res<()> {
        if let Some(task) = task_id {
            let owner: Option<i64> = self
                .conn
                .query_row("SELECT project_id FROM tasks WHERE id = ?", [task], |r| r.get(0))
                .optional()
                .map_err(e)?;
            if owner.is_none() || owner != project_id {
                return Err(t!("That task belongs to a different project.", "Diese Aufgabe gehört zu einem anderen Projekt."));
            }
        }
        let id = self.ensure_line(day, position)?;
        self.conn
            .execute(
                "UPDATE lines SET project_id = ?, task_id = ?, note = ? WHERE id = ?",
                params![project_id, task_id, note, id],
            )
            .map_err(e)?;
        Ok(())
    }

    /// Types over the recorded time of a line.
    pub fn set_seconds(&self, day: &str, position: i64, seconds: i64) -> Res<()> {
        if !(0..=DAY_SECONDS).contains(&seconds) {
            return Err(t!("A row can hold up to 24 hours.", "Eine Zeile fasst höchstens 24 Stunden."));
        }
        let id = self.ensure_line(day, position)?;
        if self.running()?.is_some_and(|r| r.line_id == id) {
            return Err(t!("Pause or stop the timer before changing this time.", "Halte die Uhr an, bevor du diese Zeit änderst."));
        }
        self.conn
            .execute(
                "UPDATE lines SET adjust = ?1 - COALESCE((SELECT SUM(end - start) FROM segments
                 WHERE line_id = ?2 AND end IS NOT NULL), 0) WHERE id = ?2",
                [seconds, id],
            )
            .map_err(e)?;
        Ok(())
    }

    pub fn delete_line(&self, id: i64) -> Res<()> {
        if self.running()?.is_some_and(|r| r.line_id == id) {
            return Err(t!("Stop the timer before deleting this entry.", "Stoppe die Uhr, bevor du diesen Eintrag löschst."));
        }
        self.conn.execute("DELETE FROM lines WHERE id = ?", [id]).map_err(e)?;
        Ok(())
    }

    pub fn set_work_start(&self, day: &str, time: Option<&str>) -> Res<()> {
        self.conn
            .execute(
                "INSERT INTO days(day, work_start) VALUES(?1, ?2)
                 ON CONFLICT(day) DO UPDATE SET work_start = ?2",
                params![day, time],
            )
            .map_err(e)?;
        Ok(())
    }

    pub fn set_break_seconds(&self, day: &str, seconds: i64) -> Res<()> {
        if !(0..=DAY_SECONDS).contains(&seconds) {
            return Err(t!("A break can be up to 24 hours.", "Eine Pause kann höchstens 24 Stunden dauern."));
        }
        if self.open_break()?.is_some_and(|b| b.day == day) {
            return Err(t!("Resume work before changing the break time.", "Beende die Pause, bevor du ihre Dauer änderst."));
        }
        self.conn
            .execute(
                "INSERT INTO days(day, break_adjust) VALUES(?1, ?2 - (SELECT COALESCE(SUM(end - start), 0) FROM breaks WHERE day = ?1))
                 ON CONFLICT(day) DO UPDATE SET break_adjust = excluded.break_adjust",
                params![day, seconds],
            )
            .map_err(e)?;
        Ok(())
    }

    /// Copies projects and tasks (not notes or time) from the last used day
    /// onto an untouched sheet.
    pub fn prefill(&self, day: &str) -> Res<()> {
        if self.setting("prefill")?.as_deref() == Some("0") {
            return Ok(());
        }
        let used: bool = self
            .conn
            .query_row("SELECT EXISTS(SELECT 1 FROM lines WHERE day = ?)", [day], |r| r.get(0))
            .map_err(e)?;
        if used {
            return Ok(());
        }
        self.conn
            .execute(
                "INSERT INTO lines(day, position, project_id, task_id)
                 SELECT ?1, ROW_NUMBER() OVER (ORDER BY MIN(l.position)) - 1, l.project_id, l.task_id
                 FROM lines l JOIN projects p ON p.id = l.project_id LEFT JOIN tasks t ON t.id = l.task_id
                 WHERE p.archived = 0 AND COALESCE(t.archived, 0) = 0
                   AND l.day = (SELECT MAX(day) FROM lines WHERE day < ?1 AND project_id IS NOT NULL)
                 GROUP BY l.project_id, l.task_id",
                [day],
            )
            .map_err(e)?;
        Ok(())
    }

    // ---- projects ----

    pub fn projects(&self) -> Res<Vec<Project>> {
        let mut projects = self.all(
            &format!(
                "SELECT p.id, p.name, p.color, p.archived,
                   COALESCE((SELECT SUM({LINE_SECONDS}) FROM lines l WHERE l.project_id = p.id), 0)
                 FROM projects p ORDER BY p.name"
            ),
            [],
            |r| {
                Ok(Project {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    color: r.get(2)?,
                    archived: r.get(3)?,
                    seconds: r.get(4)?,
                    tasks: vec![],
                })
            },
        )?;
        let tasks = self.all(
            &format!(
                "SELECT t.project_id, t.id, t.name, t.archived,
                   COALESCE((SELECT SUM({LINE_SECONDS}) FROM lines l WHERE l.task_id = t.id), 0)
                 FROM tasks t ORDER BY t.name"
            ),
            [],
            |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    Task { id: r.get(1)?, name: r.get(2)?, archived: r.get(3)?, seconds: r.get(4)? },
                ))
            },
        )?;
        for (project_id, task) in tasks {
            if let Some(p) = projects.iter_mut().find(|p| p.id == project_id) {
                p.tasks.push(task);
            }
        }
        Ok(projects)
    }

    pub fn find_project(&self, name: &str) -> Res<Option<i64>> {
        self.conn
            .query_row("SELECT id FROM projects WHERE name = ?", [clean_name(name)?], |r| r.get(0))
            .optional()
            .map_err(e)
    }

    pub fn find_task(&self, project_id: i64, name: &str) -> Res<Option<i64>> {
        self.conn
            .query_row(
                "SELECT id FROM tasks WHERE project_id = ? AND name = ?",
                params![project_id, clean_name(name)?],
                |r| r.get(0),
            )
            .optional()
            .map_err(e)
    }

    /// Returns the existing project of that name, or creates it.
    pub fn add_project(&self, name: &str) -> Res<i64> {
        if let Some(id) = self.find_project(name)? {
            return Ok(id);
        }
        // Each project keeps one colour for good. Past seven, projects share a
        // neutral grey rather than repeat a hue.
        let taken: Vec<i64> =
            self.all("SELECT color FROM projects WHERE color IS NOT NULL", [], |r| r.get(0))?;
        let color = (0..COLOR_SLOTS).find(|c| !taken.contains(c));
        self.conn
            .execute("INSERT INTO projects(name, color) VALUES(?, ?)", params![clean_name(name)?, color])
            .map_err(e)?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn add_task(&self, project_id: i64, name: &str) -> Res<i64> {
        if let Some(id) = self.find_task(project_id, name)? {
            return Ok(id);
        }
        self.conn
            .execute("INSERT INTO tasks(project_id, name) VALUES(?, ?)", params![project_id, clean_name(name)?])
            .map_err(e)?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn rename(&self, kind: Kind, id: i64, name: &str) -> Res<()> {
        let name = clean_name(name)?;
        self.conn
            .execute(&format!("UPDATE {} SET name = ? WHERE id = ?", kind.table()), params![name, id])
            .map_err(|err| match err.sqlite_error_code() {
                Some(rusqlite::ErrorCode::ConstraintViolation) => t!("“{name}” already exists.", "„{name}“ gibt es schon."),
                _ => e(err),
            })?;
        Ok(())
    }

    pub fn set_archived(&self, kind: Kind, id: i64, archived: bool) -> Res<()> {
        self.conn
            .execute(&format!("UPDATE {} SET archived = ? WHERE id = ?", kind.table()), params![archived, id])
            .map_err(e)?;
        Ok(())
    }

    /// Deletes a project or task that has no time on it. Rows that merely
    /// picked it are emptied.
    pub fn delete_unused(&self, kind: Kind, id: i64) -> Res<()> {
        let col = kind.column();
        let used: bool = self
            .conn
            .query_row(
                &format!(
                    "SELECT EXISTS(SELECT 1 FROM lines l WHERE l.{col} = ? AND ({LINE_SECONDS} > 0
                     OR l.note <> '' OR EXISTS(SELECT 1 FROM segments s WHERE s.line_id = l.id)))"
                ),
                [id],
                |r| r.get(0),
            )
            .map_err(e)?;
        if used {
            return Err(t!("This has recorded entries, so it can't be deleted. Archive it instead.", "Dazu gibt es Einträge, deshalb lässt es sich nicht löschen. Archiviere es stattdessen."));
        }
        let clear = match kind {
            Kind::Project => "project_id = NULL, task_id = NULL",
            Kind::Task => "task_id = NULL",
        };
        self.conn.execute(&format!("UPDATE lines SET {clear} WHERE {col} = ?"), [id]).map_err(e)?;
        self.conn.execute(&format!("DELETE FROM {} WHERE id = ?", kind.table()), [id]).map_err(e)?;
        Ok(())
    }

    // ---- timesheet ----

    /// Lines with time on them between two days, both included.
    pub fn entries(&self, from: &str, to: &str, now: i64) -> Res<Vec<Entry>> {
        self.all(
            &format!(
                "SELECT * FROM (SELECT l.id, l.day, l.project_id, COALESCE(p.name, ''), p.color, l.task_id,
                   COALESCE(t.name, ''), l.note,
                   {LINE_SECONDS} + COALESCE((SELECT MAX(0, ?3 - s.start) FROM segments s
                                              WHERE s.line_id = l.id AND s.end IS NULL), 0) AS secs,
                   (SELECT MIN(s.start) FROM segments s WHERE s.line_id = l.id),
                   (SELECT MAX(COALESCE(s.end, ?3)) FROM segments s WHERE s.line_id = l.id),
                   EXISTS(SELECT 1 FROM segments s WHERE s.line_id = l.id AND s.end IS NULL) AS run
                 FROM lines l LEFT JOIN projects p ON p.id = l.project_id LEFT JOIN tasks t ON t.id = l.task_id
                 WHERE l.day BETWEEN ?1 AND ?2 ORDER BY l.day, l.position) WHERE secs > 0 OR run"
            ),
            params![from, to, now],
            |r| {
                Ok(Entry {
                    id: r.get(0)?,
                    day: r.get(1)?,
                    project_id: r.get(2)?,
                    project: r.get(3)?,
                    color: r.get(4)?,
                    task_id: r.get(5)?,
                    task: r.get(6)?,
                    note: r.get(7)?,
                    seconds: r.get(8)?,
                    first_start: r.get(9)?,
                    last_end: r.get(10)?,
                    running: r.get(11)?,
                })
            },
        )
    }

    pub fn append_line(&self, line: &NewLine) -> Res<()> {
        // Imported rows go below whatever the day already holds.
        let position: i64 = self
            .conn
            .query_row("SELECT COALESCE(MAX(position) + 1, 0) FROM lines WHERE day = ?", [line.day], |r| r.get(0))
            .map_err(e)?;
        let spanned = line.span.map_or(0, |(a, b)| b - a);
        self.conn
            .execute(
                "INSERT INTO lines(day, position, project_id, task_id, note, adjust) VALUES(?,?,?,?,?,?)",
                params![line.day, position, line.project_id, line.task_id, line.note, line.seconds - spanned],
            )
            .map_err(e)?;
        let id = self.conn.last_insert_rowid();
        if let Some((a, b)) = line.span {
            self.conn
                .execute("INSERT INTO segments(line_id, start, end) VALUES(?, ?, ?)", [id, a, b])
                .map_err(e)?;
        }
        Ok(())
    }

    fn all<T, P: rusqlite::Params>(
        &self,
        sql: &str,
        params: P,
        f: impl FnMut(&Row) -> rusqlite::Result<T>,
    ) -> Res<Vec<T>> {
        let mut stmt = self.conn.prepare(sql).map_err(e)?;
        let rows = stmt.query_map(params, f).map_err(e)?;
        rows.collect::<rusqlite::Result<Vec<_>>>().map_err(e)
    }
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Project,
    Task,
}

impl Kind {
    fn table(self) -> &'static str {
        match self {
            Kind::Project => "projects",
            Kind::Task => "tasks",
        }
    }
    fn column(self) -> &'static str {
        match self {
            Kind::Project => "project_id",
            Kind::Task => "task_id",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const D: &str = "2026-12-28";
    const T: i64 = 1_798_000_000;

    fn secs(db: &Db, day: &str, pos: i64) -> i64 {
        db.day(day).unwrap().lines.iter().find(|l| l.position == pos).unwrap().seconds
    }

    #[test]
    fn start_pause_resume_stop() {
        let db = Db::memory();
        db.start(D, 0, T, D).unwrap();
        db.pause(T + 600).unwrap();
        assert!(db.running().unwrap().is_none());
        db.resume(T + 900).unwrap();
        assert_eq!(db.running().unwrap().unwrap().seconds, 600);
        db.stop(T + 1000).unwrap();
        assert_eq!(secs(&db, D, 0), 700);
        let day = db.day(D).unwrap();
        assert_eq!(day.breaks[0].end.unwrap() - day.breaks[0].start, 300);
        assert!(db.open_break().unwrap().is_none());
    }

    #[test]
    fn only_one_row_runs() {
        let db = Db::memory();
        db.start(D, 0, T, D).unwrap();
        db.start(D, 3, T + 60, D).unwrap();
        assert_eq!(secs(&db, D, 0), 60);
        assert_eq!(db.running().unwrap().unwrap().position, 3);
        // Starting the running row again must not restart it.
        db.start(D, 3, T + 90, D).unwrap();
        assert_eq!(db.running().unwrap().unwrap().start, T + 60);
        // Starting another row during a break ends the break.
        db.pause(T + 120).unwrap();
        db.start(D, 0, T + 180, D).unwrap();
        assert!(db.open_break().unwrap().is_none());
        db.stop(T + 200).unwrap();
        assert_eq!(db.state(T + 200, D).unwrap().last.unwrap().position, 0);
        assert!(db.state(T + 200, "2026-12-29").unwrap().last.is_none());
    }

    #[test]
    fn timer_refuses_other_days_and_survives_clock_moving_back() {
        let db = Db::memory();
        assert!(db.start("2026-12-27", 0, T, D).is_err());
        db.start(D, 0, T, D).unwrap();
        db.stop(T - 500).unwrap();
        assert_eq!(secs(&db, D, 0), 0);
    }

    #[test]
    fn typed_time_replaces_and_timer_adds_to_it() {
        let db = Db::memory();
        db.start(D, 0, T, D).unwrap();
        assert!(db.set_seconds(D, 0, 60).is_err());
        db.stop(T + 1000).unwrap();
        db.set_seconds(D, 0, 600).unwrap();
        assert_eq!(secs(&db, D, 0), 600);
        db.start(D, 0, T + 2000, D).unwrap();
        db.stop(T + 2100).unwrap();
        assert_eq!(secs(&db, D, 0), 700);
        assert!(db.set_seconds(D, 0, DAY_SECONDS + 1).is_err());
        assert!(db.set_seconds(D, 0, -1).is_err());
    }

    #[test]
    fn gap_can_be_left_out_or_kept() {
        for keep in [false, true] {
            let db = Db::memory();
            db.start(D, 0, T, D).unwrap();
            assert!(!db.heartbeat(T + 100, D, None).unwrap());
            assert!(db.heartbeat(T + 4000, D, None).unwrap());
            assert_eq!(db.gap().unwrap(), Some(Gap { start: T + 100, end: T + 4000, idle: false }));
            db.resolve_gap(keep, T + 4010, D).unwrap();
            assert!(db.gap().unwrap().is_none());
            assert!(db.running().unwrap().is_some());
            db.stop(T + 4100).unwrap();
            assert_eq!(secs(&db, D, 0), if keep { 4100 } else { 200 });
        }
    }

    #[test]
    fn idle_time_is_asked_about_and_ends_when_the_user_is_back() {
        let db = Db::memory();
        let beat = |at: i64, idle: i64| db.heartbeat(T + at, D, Some(idle)).unwrap();
        db.start(D, 0, T, D).unwrap();
        // Time before the start does not count as away.
        assert!(!beat(100, 5000));
        for at in (120..=800).step_by(20) {
            beat(at, at - 100);
        }
        assert_eq!(db.gap().unwrap(), Some(Gap { start: T + 100, end: T + 800, idle: true }));
        assert!(!beat(820, 5));
        assert!(!beat(840, 0));
        db.resolve_gap(false, T + 850, D).unwrap();
        let day = db.day(D).unwrap();
        assert_eq!(day.lines[0].seconds, 100);
        assert_eq!(db.running().unwrap().unwrap().start, T + 800);

        db.set_setting("idle", "0").unwrap();
        for at in (860..=3000).step_by(20) {
            assert!(!beat(at, at));
        }
    }

    #[test]
    fn gap_overnight_stops_the_timer() {
        let db = Db::memory();
        db.start(D, 0, T, D).unwrap();
        db.heartbeat(T + 100, D, None).unwrap();
        db.heartbeat(T + 60_000, "2026-12-29", None).unwrap();
        db.resolve_gap(false, T + 60_005, "2026-12-29").unwrap();
        assert!(db.running().unwrap().is_none());
        assert_eq!(secs(&db, D, 0), 100);
    }

    #[test]
    fn break_left_open_overnight_ends_when_last_seen() {
        let db = Db::memory();
        db.start(D, 0, T, D).unwrap();
        db.pause(T + 100).unwrap();
        db.heartbeat(T + 200, D, None).unwrap();
        db.heartbeat(T + 60_000, "2026-12-29", None).unwrap();
        assert!(db.open_break().unwrap().is_none());
        assert_eq!(db.day(D).unwrap().breaks[0].end, Some(T + 200));
    }

    #[test]
    fn prefill_copies_tasks_once_without_time_notes_or_archived() {
        let db = Db::memory();
        let p = db.add_project("Alpha").unwrap();
        let (a, b) = (db.add_task(p, "One").unwrap(), db.add_task(p, "Two").unwrap());
        db.set_line("2026-12-24", 0, Some(p), Some(a), "note").unwrap();
        db.set_seconds("2026-12-24", 0, 500).unwrap();
        db.set_line("2026-12-24", 1, Some(p), Some(b), "").unwrap();
        db.set_line("2026-12-24", 4, Some(p), Some(a), "same task twice").unwrap();
        db.set_archived(Kind::Task, b, true).unwrap();
        db.prefill(D).unwrap();
        db.prefill(D).unwrap();
        let lines = db.day(D).unwrap().lines;
        assert_eq!(lines.len(), 1);
        assert_eq!((lines[0].task_id, lines[0].seconds, lines[0].note.as_str()), (Some(a), 0, ""));
        assert_eq!(lines[0].task_total, 500);
    }

    #[test]
    fn projects_are_unique_and_protected() {
        let db = Db::memory();
        let p = db.add_project("  Alpha  One ").unwrap();
        assert_eq!(db.add_project("alpha one").unwrap(), p);
        let q = db.add_project("Beta").unwrap();
        assert!(db.rename(Kind::Project, q, "ALPHA ONE").unwrap_err().contains("already exists"));
        assert!(db.add_project("  ").is_err());
        let t = db.add_task(p, "Task").unwrap();
        assert!(db.set_line(D, 0, Some(q), Some(t), "").is_err());
        db.set_line(D, 0, Some(p), Some(t), "").unwrap();
        db.set_seconds(D, 0, 60).unwrap();
        assert!(db.delete_unused(Kind::Project, p).is_err());
        db.set_seconds(D, 0, 0).unwrap();
        db.delete_unused(Kind::Project, p).unwrap();
        assert_eq!(db.projects().unwrap().len(), 1);
    }

    #[test]
    fn colours_are_never_reused_past_seven() {
        let db = Db::memory();
        for i in 0..10 {
            db.add_project(&format!("P{i}")).unwrap();
        }
        let got: Vec<_> = db.projects().unwrap().iter().map(|p| p.color).collect();
        assert_eq!(got[6], Some(6));
        assert_eq!(got[7..], [None, None, None]);
    }

    #[test]
    fn break_time_can_be_typed() {
        let db = Db::memory();
        db.start(D, 0, T, D).unwrap();
        db.pause(T + 10).unwrap();
        assert!(db.set_break_seconds(D, 5).is_err());
        db.resume(T + 310).unwrap();
        db.set_work_start(D, Some("09:00")).unwrap();
        db.set_break_seconds(D, 1800).unwrap();
        let d = db.day(D).unwrap();
        assert_eq!(d.break_adjust + 300, 1800);
        assert_eq!(d.work_start.as_deref(), Some("09:00"));
    }

    #[test]
    fn entries_include_the_running_row_and_skip_empty_ones() {
        let db = Db::memory();
        let p = db.add_project("Alpha").unwrap();
        db.set_line(D, 0, Some(p), None, "").unwrap();
        db.start(D, 1, T, D).unwrap();
        let got = db.entries(D, D, T + 50).unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!((got[0].seconds, got[0].running), (50, true));
        assert!(db.delete_line(got[0].id).is_err());
    }

    #[test]
    fn failed_work_is_rolled_back() {
        let mut db = Db::memory();
        let r: Res<()> = db.atomic(|db| {
            db.add_project("Alpha")?;
            Err("no".into())
        });
        assert!(r.is_err());
        assert!(db.projects().unwrap().is_empty());
    }

    #[test]
    fn running_timer_survives_reopening_the_file() {
        let path = std::env::temp_dir().join(format!("stint-test-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        Db::open(&path).unwrap().start(D, 2, T, D).unwrap();
        let db = Db::open(&path).unwrap();
        assert_eq!(db.running().unwrap().unwrap().start, T);
        drop(db);
        let _ = std::fs::remove_file(&path);
    }
}
