//! Writing entries to CSV or Excel. The columns are the ones the importer
//! recognises, so an export can be imported on another computer.

use crate::db::{Entry, Res};
use crate::t;
use crate::parse::hms;
use chrono::{Local, NaiveDate, TimeZone};
use rust_xlsxwriter::{Format, Workbook, XlsxError};
use std::path::Path;

/// Texts in the exported file, in the language of the interface.
pub struct Words {
    pub head: [&'static str; 8],
    entries: &'static str,
    totals: &'static str,
    total: &'static str,
}

const ENGLISH: Words = Words {
    head: ["Date", "Project", "Task", "Start", "End", "Time", "Hours", "Note"],
    entries: "Entries",
    totals: "Totals",
    total: "Total",
};
pub const GERMAN: Words = Words {
    head: ["Datum", "Projekt", "Aufgabe", "Beginn", "Ende", "Zeit", "Stunden", "Notiz"],
    entries: "Einträge",
    totals: "Summen",
    total: "Summe",
};

const FORMULA: [char; 6] = ['=', '+', '-', '@', '\t', '\r'];

/// Spreadsheets run CSV cells that start like a formula. A leading apostrophe
/// keeps them text; `unguard` takes it off again on import.
fn guard(text: &str) -> String {
    if text.starts_with(FORMULA) { format!("'{text}") } else { text.to_string() }
}

pub fn unguard(text: &str) -> &str {
    text.strip_prefix('\'').filter(|rest| rest.starts_with(FORMULA)).unwrap_or(text)
}

fn clock(t: Option<i64>) -> String {
    t.and_then(|t| Local.timestamp_opt(t, 0).single()).map(|t| t.format("%H:%M").to_string()).unwrap_or_default()
}

pub fn write(path: &Path, entries: &[Entry], german: bool) -> Res<()> {
    let fail = |e: String| t!("The file could not be saved. If it is open in another program, close it and try again. ({e})", "Die Datei ließ sich nicht speichern. Falls sie in einem anderen Programm offen ist, schließe sie und versuche es noch einmal. ({e})");
    match path.extension().and_then(|x| x.to_str()).unwrap_or("").to_lowercase().as_str() {
        "csv" => write_csv(path, entries, german).map_err(|e| fail(e.to_string())),
        "xlsx" => write_xlsx(path, entries, if german { &GERMAN } else { &ENGLISH }).map_err(|e| fail(e.to_string())),
        _ => Err(t!("Save the file as .csv or .xlsx.", "Speichere die Datei als .csv oder .xlsx.")),
    }
}

fn write_csv(path: &Path, entries: &[Entry], german: bool) -> Result<(), Box<dyn std::error::Error>> {
    // The byte order mark makes Excel read the file as UTF-8.
    let mut out = vec![0xEF, 0xBB, 0xBF];
    {
        // German Excel splits columns at semicolons and reads 1,5, not 1.5.
        let delimiter = if german { b';' } else { b',' };
        let mut w = csv::WriterBuilder::new().delimiter(delimiter).from_writer(&mut out);
        w.write_record(if german { GERMAN.head } else { ENGLISH.head })?;
        for x in entries {
            let hours = format!("{:.2}", x.seconds as f64 / 3600.0);
            w.write_record([
                &x.day,
                &guard(&x.project),
                &guard(&x.task),
                &clock(x.first_start),
                &clock(x.last_end),
                &hms(x.seconds),
                &if german { hours.replace('.', ",") } else { hours },
                &guard(&x.note),
            ])?;
        }
        w.flush()?;
    }
    std::fs::write(path, out)?;
    Ok(())
}

fn write_xlsx(path: &Path, entries: &[Entry], words: &Words) -> Result<(), XlsxError> {
    let mut book = Workbook::new();
    let bold = Format::new().set_bold();
    let date = Format::new().set_num_format("yyyy-mm-dd");
    let time = Format::new().set_num_format("[h]:mm:ss");
    let hours = Format::new().set_num_format("0.00");
    let wrap = Format::new().set_text_wrap();
    let days = |s: i64| s as f64 / 86_400.0;

    let sheet = book.add_worksheet().set_name(words.entries)?;
    for (c, h) in words.head.iter().enumerate() {
        sheet.write_with_format(0, c as u16, *h, &bold)?;
    }
    for (c, w) in [12, 24, 28, 8, 8, 11, 8, 60].into_iter().enumerate() {
        sheet.set_column_width(c as u16, w)?;
    }
    sheet.set_freeze_panes(1, 0)?;
    for (i, x) in entries.iter().enumerate() {
        let r = i as u32 + 1;
        match NaiveDate::parse_from_str(&x.day, "%Y-%m-%d") {
            Ok(d) => sheet.write_with_format(r, 0, &d, &date)?,
            Err(_) => sheet.write(r, 0, &x.day)?,
        };
        sheet.write_string(r, 1, &x.project)?;
        sheet.write_string(r, 2, &x.task)?;
        sheet.write_string(r, 3, clock(x.first_start))?;
        sheet.write_string(r, 4, clock(x.last_end))?;
        sheet.write_with_format(r, 5, days(x.seconds), &time)?;
        sheet.write_with_format(r, 6, x.seconds as f64 / 3600.0, &hours)?;
        sheet.write_string_with_format(r, 7, &x.note, &wrap)?;
    }

    let mut totals: Vec<(&str, &str, i64)> = vec![];
    for x in entries {
        match totals.iter_mut().find(|t| t.0 == x.project && t.1 == x.task) {
            Some(t) => t.2 += x.seconds,
            None => totals.push((&x.project, &x.task, x.seconds)),
        }
    }
    totals.sort_by_key(|t| (t.0.to_lowercase(), t.1.to_lowercase()));
    let sheet = book.add_worksheet().set_name(words.totals)?;
    for (c, (h, w)) in [(1, 24), (2, 28), (5, 11), (6, 8)].into_iter().enumerate() {
        sheet.write_with_format(0, c as u16, words.head[h], &bold)?;
        sheet.set_column_width(c as u16, w)?;
    }
    let total: i64 = totals.iter().map(|t| t.2).sum();
    for (i, (p, t, s)) in totals.iter().chain([&(words.total, "", total)]).enumerate() {
        let r = i as u32 + 1;
        sheet.write_string(r, 0, *p)?;
        sheet.write_string(r, 1, *t)?;
        sheet.write_with_format(r, 2, days(*s), &time)?;
        sheet.write_with_format(r, 3, *s as f64 / 3600.0, &hours)?;
    }
    book.save(path)
}

#[cfg(test)]
mod tests {
    use crate::db::Db;
    use crate::import::{open, run, Mapping};
    use crate::parse::DateOrder::{Dmy, Mdy};
    use std::path::PathBuf;

    const NOW: i64 = 1_798_000_000;

    fn file(name: &str, bytes: &[u8]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("stint-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }

    fn all(db: &Db) -> Vec<(String, String, String, String, i64)> {
        db.entries("0000", "9999", NOW)
            .unwrap()
            .into_iter()
            .map(|x| (x.day, x.project, x.task, x.note, x.seconds))
            .collect()
    }

    #[test]
    fn german_excel_csv() {
        // Semicolons, comma decimals, Windows-1252 umlauts, title line, total row.
        let mut bytes = b"Arbeitszeiten Dezember\r\nDatum;Projekt;Aufgabe;Dauer;Bemerkung\r\n".to_vec();
        bytes.extend(b"03.12.2026;M\xFCller;Entwurf;1,5;\"eins; zwei\"\r\n04.12.2026;m\xFCller;Entwurf;0:45;\r\n;;Summe;2,25;\r\n");
        let path = file("de.csv", &bytes);
        let opened = open(&path, None).unwrap();
        assert_eq!(opened.mapping, Mapping { date: Some(0), project: Some(1), task: Some(2), duration: Some(3), note: Some(4), ..Default::default() });
        let db = Db::memory();
        let dry = run(&db, &path, None, &opened.mapping, Dmy, NOW, false).unwrap();
        assert_eq!((dry.entries, dry.new_projects, dry.new_tasks, dry.problem_count), (2, 1, 1, 1));
        assert_eq!(dry.problems[0].row, 5);
        assert!(all(&db).is_empty() && db.projects().unwrap().is_empty(), "a preview writes nothing");
        run(&db, &path, None, &opened.mapping, Dmy, NOW, true).unwrap();
        assert_eq!(all(&db)[0], ("2026-12-03".into(), "Müller".into(), "Entwurf".into(), "eins; zwei".into(), 5400));
        assert_eq!(all(&db)[1].4, 2700);
        // The same file again adds nothing.
        let again = run(&db, &path, None, &opened.mapping, Dmy, NOW, true).unwrap();
        assert_eq!((again.entries, again.duplicates), (0, 2));
    }

    #[test]
    fn start_and_end_past_midnight_and_month_first_dates() {
        let path = file("span.csv", b"Date,Project,Start,End\n12/03/2026,Ops,22:00,01:30\n12/03/2026,Ops,22:00,01:30\n12/03/2026,Ops,late,01:30\n");
        let opened = open(&path, None).unwrap();
        let db = Db::memory();
        let s = run(&db, &path, None, &opened.mapping, Mdy, NOW, true).unwrap();
        assert_eq!((s.entries, s.problem_count), (2, 1), "identical rows in one file are both kept");
        assert_eq!((all(&db)[0].0.as_str(), all(&db)[0].4), ("2026-12-03", 12_600));
        assert_eq!(db.day("2026-12-03").unwrap().segments.len(), 2);
    }

    #[test]
    fn list_of_tasks_without_hours() {
        let path = file("tasks.csv", b"Project,Task\nA,One\nA,Two\nB,One\n");
        let opened = open(&path, None).unwrap();
        let db = Db::memory();
        let s = run(&db, &path, None, &opened.mapping, Dmy, NOW, true).unwrap();
        assert_eq!((s.entries, s.new_projects, s.new_tasks), (0, 2, 3));
        assert_eq!(db.projects().unwrap()[0].tasks.len(), 2);
    }

    #[test]
    fn exports_import_back_unchanged() {
        let db = Db::memory();
        let p = db.add_project("Ma'an, \"Haus\"").unwrap();
        let t = db.add_task(p, "مهمة").unwrap();
        db.set_line("2026-12-28", 0, Some(p), Some(t), "line one\nline two; =1+1").unwrap();
        db.start("2026-12-28", 0, NOW, "2026-12-28").unwrap();
        db.stop(NOW + 3725).unwrap();
        db.set_line("2026-12-27", 0, Some(p), None, "").unwrap();
        db.set_seconds("2026-12-27", 0, 86_400).unwrap();
        for (name, german) in [("out.csv", false), ("out.xlsx", false), ("de-out.csv", true), ("de-out.xlsx", true)] {
            let path = file(name, b"");
            super::write(&path, &db.entries("0000", "9999", NOW).unwrap(), german).unwrap();
            let opened = open(&path, None).unwrap();
            assert_eq!(opened.mapping.duration, Some(5), "{name}");
            let copy = Db::memory();
            let s = run(&copy, &path, None, &opened.mapping, Dmy, NOW, true).unwrap();
            assert_eq!(s.problem_count, 0, "{name}: {:?}", s.problems);
            assert_eq!(all(&copy), all(&db), "{name}");
            // Importing an export into its own source changes nothing.
            assert_eq!(run(&db, &path, None, &opened.mapping, Dmy, NOW, true).unwrap().entries, 0, "{name}");
        }
    }

    #[test]
    fn unreadable_files_say_why() {
        assert!(open(&file("x.pdf", b"x"), None).unwrap_err().contains("CSV or Excel"));
        assert!(open(&file("bad.xlsx", b"not a zip"), None).is_err());
        assert!(open(&file("empty.csv", b"\n\n"), None).unwrap_err().contains("empty"));
    }

    #[test]
    fn exports_with_awkward_notes_come_back_whole() {
        let db = Db::memory();
        let p = db.add_project("=Sum, Ltd").unwrap();
        let note = "- a, b, c, d, e, f, g, h, i, j";
        db.set_line("2026-12-27", 0, Some(p), None, note).unwrap();
        db.set_seconds("2026-12-27", 0, 3600).unwrap();
        for german in [false, true] {
            let path = file(if german { "de-awkward.csv" } else { "awkward.csv" }, b"");
            super::write(&path, &db.entries("0000", "9999", NOW).unwrap(), german).unwrap();
            let text = std::fs::read_to_string(&path).unwrap();
            assert!(text.contains("'=Sum") && text.contains("'- a"), "{text}");
            let map = open(&path, None).unwrap().mapping;
            assert_eq!(map.duration, Some(5));
            let copy = Db::memory();
            crate::import::run(&copy, &path, None, &map, crate::parse::DateOrder::Dmy, NOW, true).unwrap();
            let got = &copy.entries("0000", "9999", NOW).unwrap()[0];
            assert_eq!((got.project.as_str(), got.note.as_str(), got.seconds), ("=Sum, Ltd", note, 3600));
        }
    }

    #[test]
    fn hours_beat_a_time_of_day_in_other_files() {
        let path = file("zeit.csv", b"Datum;Projekt;Zeit;Stunden\n01.12.2026;Website;08:00;2\n");
        assert_eq!(open(&path, None).unwrap().mapping.duration, Some(3));
    }
}
