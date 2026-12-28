mod db;
mod export;
mod idle;
mod import;
mod lang;
mod mini;
mod parse;

use chrono::{Local, NaiveDate};
use db::{AppState, Day, Db, Entry, Kind, Project, Res};
use import::{Mapping, Opened, Summary};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State, UserAttentionType, WindowEvent, WebviewWindow};

struct Store(Mutex<Db>);

impl Store {
    fn get(&self) -> MutexGuard<'_, Db> {
        self.0.lock().unwrap_or_else(|p| p.into_inner())
    }
}

/// Holds the full window's place while the corner bar is showing.
struct Bar(Mutex<Option<mini::Full>>);

type S<'a> = State<'a, Store>;

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

fn today() -> String {
    Local::now().format("%Y-%m-%d").to_string()
}

fn check_day(day: &str) -> Res<()> {
    match NaiveDate::parse_from_str(day, "%Y-%m-%d") {
        Ok(d) if d.format("%Y-%m-%d").to_string() == day => Ok(()),
        _ => Err(t!("That is not a valid date.", "Das ist kein gültiges Datum.")),
    }
}

fn typed_duration(text: &str) -> Res<i64> {
    parse::duration(text).ok_or_else(|| t!("Type a time like 1:30 or 1.5.", "Gib eine Zeit wie 1:30 oder 1,5 ein."))
}

#[tauri::command]
fn get_state(s: S) -> Res<AppState> {
    s.get().state(now(), &today())
}

#[tauri::command]
fn get_day(s: S, day: String) -> Res<Day> {
    check_day(&day)?;
    let mut db = s.get();
    if day == today() {
        db.atomic(|db| db.prefill(&day))?;
    }
    db.day(&day)
}

#[tauri::command]
fn get_projects(s: S) -> Res<Vec<Project>> {
    s.get().projects()
}

#[tauri::command]
fn get_entries(s: S, from: String, to: String) -> Res<Vec<Entry>> {
    s.get().entries(&from, &to, now())
}

#[tauri::command]
fn start_timer(s: S, day: String, position: i64) -> Res<()> {
    s.get().atomic(|db| db.start(&day, position, now(), &today()))
}

#[tauri::command]
fn pause_timer(s: S) -> Res<()> {
    s.get().atomic(|db| db.pause(now()))
}

#[tauri::command]
fn resume_timer(s: S) -> Res<()> {
    s.get().atomic(|db| db.resume(now()))
}

#[tauri::command]
fn stop_timer(s: S) -> Res<()> {
    s.get().atomic(|db| db.stop(now()))
}

#[tauri::command]
fn resolve_gap(s: S, keep: bool) -> Res<()> {
    s.get().atomic(|db| db.resolve_gap(keep, now(), &today()))
}

#[tauri::command]
fn set_line(s: S, day: String, position: i64, project_id: Option<i64>, task_id: Option<i64>, note: String) -> Res<()> {
    check_day(&day)?;
    s.get().atomic(|db| db.set_line(&day, position, project_id, task_id, &note))
}

#[tauri::command]
fn set_time(s: S, day: String, position: i64, text: String) -> Res<()> {
    check_day(&day)?;
    let seconds = typed_duration(&text)?;
    s.get().atomic(|db| db.set_seconds(&day, position, seconds))
}

#[tauri::command]
fn delete_line(s: S, id: i64) -> Res<()> {
    s.get().delete_line(id)
}

#[tauri::command]
fn set_work_start(s: S, day: String, text: String) -> Res<()> {
    check_day(&day)?;
    let time = if text.trim().is_empty() {
        None
    } else {
        let t = parse::time_of_day(&text).ok_or_else(|| t!("Type a time of day like 09:00.", "Gib eine Uhrzeit wie 09:00 ein."))?;
        Some(parse::hms(t)[..5].to_string())
    };
    s.get().set_work_start(&day, time.as_deref())
}

#[tauri::command]
fn set_break(s: S, day: String, text: String) -> Res<()> {
    check_day(&day)?;
    let seconds = typed_duration(&text)?;
    s.get().atomic(|db| db.set_break_seconds(&day, seconds))
}

#[tauri::command]
fn set_lang(s: S, lang: String) -> Res<()> {
    let german = lang == "de";
    lang::set_german(german);
    s.get().set_setting("lang", if german { "de" } else { "en" })
}

#[tauri::command]
fn set_idle(s: S, minutes: i64) -> Res<()> {
    s.get().set_setting("idle", &minutes.clamp(0, 240).to_string())
}

#[tauri::command]
fn set_prefill(s: S, on: bool) -> Res<()> {
    s.get().set_setting("prefill", if on { "1" } else { "0" })
}

#[tauri::command]
fn add_project(s: S, name: String) -> Res<i64> {
    s.get().add_project(&name)
}

#[tauri::command]
fn add_task(s: S, project_id: i64, name: String) -> Res<i64> {
    s.get().add_task(project_id, &name)
}

#[tauri::command]
fn rename(s: S, kind: Kind, id: i64, name: String) -> Res<()> {
    s.get().rename(kind, id, &name)
}

#[tauri::command]
fn set_archived(s: S, kind: Kind, id: i64, archived: bool) -> Res<()> {
    s.get().set_archived(kind, id, archived)
}

#[tauri::command]
fn delete_unused(s: S, kind: Kind, id: i64) -> Res<()> {
    s.get().atomic(|db| db.delete_unused(kind, id))
}

#[tauri::command(async)]
fn open_import(path: PathBuf, sheet: Option<String>) -> Res<Opened> {
    import::open(&path, sheet.as_deref())
}

#[tauri::command(async)]
fn run_import(s: S, path: PathBuf, sheet: Option<String>, mapping: Mapping, order: parse::DateOrder, commit: bool) -> Res<Summary> {
    s.get().atomic(|db| import::run(db, &path, sheet.as_deref(), &mapping, order, now(), commit))
}

#[tauri::command(async)]
fn export_entries(s: S, path: PathBuf, from: String, to: String) -> Res<()> {
    let entries = s.get().entries(&from, &to, now())?;
    export::write(&path, &entries, lang::german())
}

/// Says whether the widget is see-through.
#[tauri::command]
fn set_mini(s: S, bar: State<Bar>, window: WebviewWindow, on: bool, zoom: f64) -> Res<bool> {
    let mut full = bar.0.lock().unwrap_or_else(|p| p.into_inner());
    let fail = |e: tauri::Error| t!("The window could not be changed: {e}", "Das Fenster ließ sich nicht ändern: {e}");
    match (on, full.is_some()) {
        (true, false) => *full = Some(mini::shrink(&window, &s.get(), zoom).map_err(fail)?),
        (false, true) => {
            mini::grow(&window, &s.get(), full.as_ref().unwrap()).map_err(fail)?;
            *full = None;
        }
        _ => {}
    }
    Ok(on && mini::glass(&window, true))
}

fn beat(app: &AppHandle) {
    let idle = idle::seconds();
    let result = app.state::<Store>().get().atomic(|db| {
        let asked = db.gap()?.is_some();
        let changed = db.heartbeat(now(), &today(), idle)?;
        Ok((changed, !asked && db.gap()?.is_some()))
    });
    let Ok((changed, asks)) = result else { return };
    if changed {
        let _ = app.emit("changed", ());
    }
    if let Some(w) = app.get_webview_window("main").filter(|_| asks) {
        // A question is waiting: make sure it is seen on coming back.
        let _ = w.unminimize();
        let _ = w.request_user_attention(Some(UserAttentionType::Critical));
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let db = Db::open(&dir.join("stint.db"))?;
            lang::set_german(db.setting("lang")?.as_deref() == Some("de"));
            app.manage(Store(Mutex::new(db)));
            app.manage(Bar(Mutex::new(None)));
            let handle = app.handle().clone();
            beat(&handle);
            std::thread::spawn(move || loop {
                std::thread::sleep(Duration::from_secs(20));
                beat(&handle);
            });
            Ok(())
        })
        .on_window_event(|window, event| {
            if !matches!(event, WindowEvent::Focused(false)) {
                return;
            }
            // Once Windows is done with its own drawing.
            let app = window.app_handle().clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(50));
                let _ = app.clone().run_on_main_thread(move || {
                    let shrunk = app.state::<Bar>().0.lock().unwrap_or_else(|p| p.into_inner()).is_some();
                    if let Some(w) = app.get_webview_window("main").filter(|_| shrunk) {
                        mini::stay_clear(&w);
                    }
                });
            });
        })
        .invoke_handler(tauri::generate_handler![
            get_state, get_day, get_projects, get_entries, start_timer, pause_timer, resume_timer, stop_timer,
            resolve_gap, set_line, set_time, delete_line, set_work_start, set_break, set_lang, set_prefill, set_idle,
            add_project, add_task, rename, set_archived, delete_unused, open_import, run_import, export_entries,
            set_mini
        ])
        .run(tauri::generate_context!())
        .expect("Stint could not start");
}
