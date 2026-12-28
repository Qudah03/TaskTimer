//! Reading a CSV or Excel file into day sheets. Nothing is written until the
//! user has seen what each row turns into.

use crate::db::{Db, NewLine, Res, DAY_SECONDS};
use crate::parse::{cell_date, cell_duration, cell_text, cell_time_of_day, DateOrder};
use crate::export::{unguard, GERMAN};
use crate::t;
use calamine::{open_workbook_auto, Data, Reader};
use chrono::{Local, NaiveDate, TimeZone};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::Path;

const PREVIEW_ROWS: usize = 100;
const MAX_PROBLEMS: usize = 200;

#[derive(Deserialize, Serialize, Clone, Default, Debug, PartialEq)]
pub struct Mapping {
    pub date: Option<usize>,
    pub project: Option<usize>,
    pub task: Option<usize>,
    pub note: Option<usize>,
    pub duration: Option<usize>,
    pub start: Option<usize>,
    pub end: Option<usize>,
}

#[derive(Serialize, Debug)]
pub struct Opened {
    pub sheets: Vec<String>,
    pub sheet: Option<String>,
    pub columns: Vec<String>,
    pub mapping: Mapping,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct PreviewRow {
    pub row: usize,
    pub day: String,
    pub project: String,
    pub task: String,
    pub note: String,
    pub seconds: Option<i64>,
    pub duplicate: bool,
}

#[derive(Serialize, Debug)]
pub struct Problem {
    pub row: usize,
    pub message: String,
}

#[derive(Serialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub rows: Vec<PreviewRow>,
    /// Entries that will be (or were) added.
    pub entries: usize,
    pub seconds: i64,
    pub duplicates: usize,
    pub new_projects: usize,
    pub new_tasks: usize,
    pub problems: Vec<Problem>,
    pub problem_count: usize,
}

struct Table {
    sheets: Vec<String>,
    sheet: Option<String>,
    /// Row number in the file, and its cells.
    rows: Vec<(usize, Vec<Data>)>,
}

struct Parsed {
    row: usize,
    day: Option<NaiveDate>,
    project: String,
    task: String,
    note: String,
    seconds: Option<i64>,
    span: Option<(i64, i64)>,
}

impl Mapping {
    fn known(&self) -> usize {
        [self.date, self.project, self.task, self.note, self.duration, self.start, self.end].iter().flatten().count()
    }
}

fn read(path: &Path, sheet: Option<&str>) -> Res<Table> {
    let ext = path.extension().and_then(|x| x.to_str()).unwrap_or("").to_lowercase();
    let mut table = match ext.as_str() {
        "csv" | "tsv" | "txt" => read_csv(path)?,
        "xlsx" | "xls" | "xlsm" | "xlsb" | "ods" => read_workbook(path, sheet)?,
        _ => return Err(t!("Choose a CSV or Excel file (.csv, .xlsx, .xls, .ods).", "Wähle eine CSV- oder Excel-Datei (.csv, .xlsx, .xls, .ods).")),
    };
    table.rows.retain(|(_, cells)| cells.iter().any(|c| !cell_text(c).is_empty()));
    // Title lines above the table have one filled cell; the header has more.
    let filled = |cells: &[Data]| cells.iter().filter(|c| !cell_text(c).is_empty()).count();
    if let Some(head) = table.rows.iter().position(|(_, c)| filled(c) >= 2) {
        table.rows.drain(..head);
    }
    if table.rows.is_empty() {
        return Err(t!("This sheet is empty.", "Dieses Blatt ist leer."));
    }
    Ok(table)
}

fn read_csv(path: &Path) -> Res<Table> {
    let bytes = std::fs::read(path).map_err(|e| t!("The file could not be opened: {e}", "Die Datei ließ sich nicht öffnen: {e}"))?;
    // Excel on Windows writes CSV in the system code page unless told otherwise.
    let text = match encoding_rs::Encoding::for_bom(&bytes) {
        Some((enc, _)) => enc.decode(&bytes).0.into_owned(),
        None => match String::from_utf8(bytes) {
            Ok(s) => s,
            Err(err) => encoding_rs::WINDOWS_1252.decode(err.as_bytes()).0.into_owned(),
        },
    };
    let head: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).take(5).collect();
    let delimiter = [b';', b'\t', b',']
        .into_iter()
        // The right one splits some line into known column names. Counting alone
        // would let a note full of commas win.
        .max_by_key(|d| {
            let score = |l: &&str| {
                let cells: Vec<String> = l.split(*d as char).map(|c| c.trim_matches(['"', ' ']).to_string()).collect();
                (guess(&cells).known(), cells.len())
            };
            head.iter().map(score).max()
        })
        .unwrap();
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .delimiter(delimiter)
        .from_reader(text.as_bytes());
    let mut rows = vec![];
    // The reader's own line count is off after \r\n, so count from its offset.
    let (raw, mut at, mut line) = (text.as_bytes(), 0, 1);
    for record in reader.records() {
        let record = record.map_err(|e| t!("The CSV file could not be read: {e}", "Die CSV-Datei ließ sich nicht lesen: {e}"))?;
        let begins = record.position().map_or(0, |p| p.byte() as usize);
        while at < raw.len() && (at < begins || matches!(raw[at], b'\r' | b'\n')) {
            line += usize::from(raw[at] == b'\n');
            at += 1;
        }
        rows.push((line, record.iter().map(|c| Data::String(unguard(c.trim()).to_string())).collect()));
    }
    Ok(Table { sheets: vec![], sheet: None, rows })
}

fn read_workbook(path: &Path, sheet: Option<&str>) -> Res<Table> {
    let fail = |e: calamine::Error| t!("The workbook could not be read. If it is open in Excel, close it and try again. ({e})", "Die Arbeitsmappe ließ sich nicht lesen. Falls sie in Excel offen ist, schließe sie und versuche es noch einmal. ({e})");
    let mut book = open_workbook_auto(path).map_err(fail)?;
    let sheets = book.sheet_names();
    let name = match sheet {
        Some(s) if sheets.iter().any(|x| x == s) => s.to_string(),
        _ => sheets.first().cloned().ok_or_else(|| t!("This workbook has no sheets.", "Diese Arbeitsmappe hat keine Blätter."))?,
    };
    let range = book.worksheet_range(&name).map_err(fail)?;
    let first = range.start().map_or(0, |(r, _)| r as usize) + 1;
    let rows = range.rows().enumerate().map(|(i, r)| (first + i, r.to_vec())).collect();
    Ok(Table { sheets, sheet: Some(name), rows })
}

fn guess(columns: &[String]) -> Mapping {
    let mut map = guess_names(columns);
    // Our own German export has the exact time under "Zeit". In other files that
    // is often a time of day, so there "Stunden" goes first.
    if columns.iter().eq(GERMAN.head) {
        map.duration = GERMAN.head.iter().position(|h| *h == "Zeit");
    }
    map
}

fn guess_names(columns: &[String]) -> Mapping {
    let mut taken = HashSet::new();
    let mut find = |names: &[&str]| {
        let norm: Vec<String> = columns.iter().map(|c| c.trim().to_lowercase()).collect();
        let hit = names
            .iter()
            .find_map(|n| norm.iter().position(|c| c == n))
            .or_else(|| names.iter().filter(|n| n.len() > 3).find_map(|n| norm.iter().position(|c| c.contains(n))))
            .filter(|i| !taken.contains(i));
        taken.extend(hit);
        hit
    };
    Mapping {
        date: find(&["date", "day", "datum", "tag"]),
        project: find(&["project", "projekt", "client", "kunde"]),
        task: find(&["task", "activity", "aufgabe", "tätigkeit"]),
        start: find(&["start", "from", "begin", "beginn", "von"]),
        end: find(&["end", "to", "stop", "ende", "bis"]),
        duration: find(&["duration", "time", "hours", "dauer", "stunden", "arbeitszeit", "zeit"]),
        note: find(&["note", "notes", "description", "comment", "notiz", "bemerkung", "beschreibung", "kommentar"]),
    }
}

pub fn open(path: &Path, sheet: Option<&str>) -> Res<Opened> {
    let table = read(path, sheet)?;
    let width = table.rows.iter().map(|r| r.1.len()).max().unwrap_or(0);
    let columns: Vec<String> = (0..width)
        .map(|i| {
            let name = table.rows[0].1.get(i).map(cell_text).unwrap_or_default();
            if name.is_empty() { {
                let n = i + 1;
                t!("Column {n}", "Spalte {n}")
            } } else { name }
        })
        .collect();
    let mapping = guess(&columns);
    Ok(Opened { sheets: table.sheets, sheet: table.sheet, columns, mapping })
}

fn local(day: NaiveDate, seconds: i64) -> Option<i64> {
    let naive = day.and_hms_opt(0, 0, 0)? + chrono::Duration::seconds(seconds);
    Local.from_local_datetime(&naive).earliest().map(|t| t.timestamp())
}

fn parse_row(row: usize, cells: &[Data], map: &Mapping, order: DateOrder) -> Res<Option<Parsed>> {
    let cell = |i: Option<usize>| i.and_then(|i| cells.get(i)).filter(|c| !cell_text(c).is_empty());
    let text = |i| cell(i).map(cell_text).unwrap_or_default();
    let tidy = |s: String| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let (project, task) = (tidy(text(map.project)), tidy(text(map.task)));

    let typed = cell(map.duration).map(|c| cell_duration(c).ok_or_else(|| { let x = cell_text(c); t!("“{x}” is not a duration.", "„{x}“ ist keine Dauer.") })).transpose()?;
    let clock = |i| cell(i).map(|c| cell_time_of_day(c).ok_or_else(|| { let x = cell_text(c); t!("“{x}” is not a time of day.", "„{x}“ ist keine Uhrzeit.") })).transpose();
    let (start, end) = (clock(map.start)?, clock(map.end)?);
    let day = cell(map.date).map(|c| cell_date(c, order).ok_or_else(|| { let x = cell_text(c); t!("“{x}” is not a date.", "„{x}“ ist kein Datum.") })).transpose()?;

    let worked = match (start, end) {
        // An end before the start means the work ran past midnight.
        (Some(a), Some(b)) => Some((a, if b < a { b + DAY_SECONDS } else { b })),
        _ => None,
    };
    let seconds = typed.or(worked.map(|(a, b)| b - a)).filter(|s| *s > 0);
    if project.is_empty() {
        if !task.is_empty() {
            return Err(t!("This row has a task but no project.", "Diese Zeile hat eine Aufgabe, aber kein Projekt."));
        }
        if seconds.is_none() {
            return Ok(None);
        }
    }
    if let Some(s) = seconds {
        if day.is_none() {
            return Err(t!("This row has hours but no date.", "Diese Zeile hat Stunden, aber kein Datum."));
        }
        if s > DAY_SECONDS {
            return Err(t!("This row has more than 24 hours for one day.", "Diese Zeile hat mehr als 24 Stunden an einem Tag."));
        }
    }
    let span = match (day, worked, seconds) {
        (Some(d), Some((a, b)), Some(_)) if b > a => local(d, a).zip(local(d, b)).filter(|(a, b)| b > a),
        _ => None,
    };
    Ok(Some(Parsed { row, day, project, task, note: text(map.note), seconds, span }))
}

/// With `commit` false this only reports what would happen.
pub fn run(db: &Db, path: &Path, sheet: Option<&str>, map: &Mapping, order: DateOrder, now: i64, commit: bool) -> Res<Summary> {
    if map.project.is_none() {
        return Err(t!("Choose which column holds the project.", "Wähle die Spalte mit dem Projekt."));
    }
    let table = read(path, sheet)?;
    let mut out = Summary::default();
    let key = |s: &str| s.to_lowercase();

    // Counted, so two identical rows in one file are both kept, while
    // importing the same file twice adds nothing.
    let mut existing: HashMap<(String, String, String, String, i64), usize> = HashMap::new();
    for x in db.entries("0000", "9999", now)? {
        *existing.entry((x.day, key(&x.project), key(&x.task), x.note.trim().to_string(), x.seconds)).or_default() += 1;
    }
    let mut projects: HashMap<String, Option<i64>> = HashMap::new();
    let mut tasks: HashMap<(String, String), Option<i64>> = HashMap::new();

    for (row, cells) in table.rows.iter().skip(1) {
        let p = match parse_row(*row, cells, map, order) {
            Ok(Some(p)) => p,
            Ok(None) => continue,
            Err(message) => {
                out.problem_count += 1;
                if out.problems.len() < MAX_PROBLEMS {
                    out.problems.push(Problem { row: *row, message });
                }
                continue;
            }
        };
        let mut project_id = None;
        let mut task_id = None;
        if !p.project.is_empty() {
            let k = key(&p.project);
            if !projects.contains_key(&k) {
                let mut id = db.find_project(&p.project)?;
                if id.is_none() {
                    out.new_projects += 1;
                    if commit {
                        id = Some(db.add_project(&p.project)?);
                    }
                }
                projects.insert(k.clone(), id);
            }
            project_id = projects[&k];
            if !p.task.is_empty() {
                let tk = (k, key(&p.task));
                if !tasks.contains_key(&tk) {
                    let mut id = project_id.map(|pid| db.find_task(pid, &p.task)).transpose()?.flatten();
                    if id.is_none() {
                        out.new_tasks += 1;
                        if let (true, Some(pid)) = (commit, project_id) {
                            id = Some(db.add_task(pid, &p.task)?);
                        }
                    }
                    tasks.insert(tk.clone(), id);
                }
                task_id = tasks[&tk];
            }
        }
        let day = p.day.map(|d| d.format("%Y-%m-%d").to_string()).unwrap_or_default();
        let mut duplicate = false;
        if let Some(seconds) = p.seconds {
            let k = (day.clone(), key(&p.project), key(&p.task), p.note.trim().to_string(), seconds);
            duplicate = match existing.get_mut(&k) {
                Some(n) if *n > 0 => {
                    *n -= 1;
                    true
                }
                _ => false,
            };
            if duplicate {
                out.duplicates += 1;
            } else {
                out.entries += 1;
                out.seconds += seconds;
                if commit {
                    db.append_line(&NewLine { day: &day, project_id, task_id, note: &p.note, seconds, span: p.span })?;
                }
            }
        }
        if out.rows.len() < PREVIEW_ROWS {
            out.rows.push(PreviewRow {
                row: p.row,
                day,
                project: p.project,
                task: p.task,
                note: p.note,
                seconds: p.seconds,
                duplicate,
            });
        }
    }
    Ok(out)
}
