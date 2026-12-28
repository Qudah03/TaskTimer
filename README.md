# Stint

A desktop time tracker: a sheet of rows per day, each with a project, a task, a
note and a timer. In English and German. Rust and SQLite behind an Angular
interface, held together by [Tauri](https://tauri.app).

![A day in Stint: the running clock, a time line of the day and one row per task](docs/day.png)

## Install it

Download `Stint_…_x64-setup.exe` from [Releases](https://github.com/Qudah03/TaskTimer/releases). It
asks whether to install for everyone on the PC (needs an administrator) or only for you. The installer
isn't signed yet, so Windows may warn: choose "More info", then "Run anyway".

For IT, a silent install for all users, from an administrator prompt:

```bat
Stint_0.3.0_x64-setup.exe /S /AllUsers
```

Each person's hours stay in their own Windows account.

## The corner widget

<img src="docs/widget.png" width="672" alt="The widget while the clock runs, on a break and stopped">

The button at the top right shrinks Stint to a small widget in the corner of the screen that stays on top
of other windows. It shows the clock, pauses, stops and continues it, and its list starts any of today's
tasks. The ticks around the time are the minutes of the current hour. Drag it
anywhere; Stint remembers where you put it. On Windows 11 it looks like glass.

## The timesheet

Totals per project and day for any period, exported to Excel or CSV.

![The timesheet with totals by project and by day](docs/timesheet.png)

## Build it

You need [Node 22+](https://nodejs.org), [Rust](https://rustup.rs) and the
[Tauri prerequisites](https://tauri.app/start/prerequisites/) for your system. On Windows
those are the Visual Studio C++ build tools; WebView2 is already part of Windows 11.

```bash
npm install
npm run app        # development, reloads as you edit
npm run app:build  # installer, in src-tauri/target/release/bundle
```

Tests:

```bash
npm test
npm run build && cd src-tauri && cargo test   # the Rust side needs the built interface
```

Every push to `main` is built, installed and started on Windows by GitHub Actions. To publish a
version, set it in `package.json`, `src-tauri/tauri.conf.json` and `src-tauri/Cargo.toml`, then create a
release with a tag such as `v0.1.0` on the Releases page. The installer is added when the build passes.

## How time is kept

- Starting a row writes the start time to the database; stopping writes the end. Nothing is
  counted in memory, so a crash loses nothing.
- One row runs at a time. Starting another stops the first. Pause records a break.
- If Stint was closed or the computer slept for over 3 minutes with the timer on, it asks whether
  to count that time.
- It also asks after 10 minutes without keyboard or mouse, on Windows only. The time is set at the
  bottom of the day sheet. Full-screen apps, such as presentations, never count as being away. Only the
  time since the last input is read, never what was typed.
- Work that runs past midnight stays on the day it started.
- Typing over a row's time keeps the start and end times and stores the difference.

## Import and export

Reads `.csv`, `.tsv`, `.xlsx`, `.xls`, `.xlsm`, `.xlsb` and `.ods`. Column names are recognised in
English and German and can be changed before importing. Plain numbers in the time column are hours
(`1.5` or `1,5`); `1:30`, `1h 30m` and `90 min` also work. Entries already recorded are skipped, so
importing the same file twice is safe. Exports can be imported again. They follow the language of the
app: in German, CSV files use semicolons and decimal commas, as German Excel expects.

## Where the data is

One file, `stint.db`, on this computer only. To back up, copy it while Stint is closed.

- Windows: `%APPDATA%\app.stint.desktop\`
- macOS: `~/Library/Application Support/app.stint.desktop/`
- Linux: `~/.local/share/app.stint.desktop/`

## Where the code is

| Path | What it does |
|---|---|
| `src-tauri/src/db.rs` | Tables, timer rules, projects, reports |
| `src-tauri/src/parse.rs` | Reading durations, dates and times |
| `src-tauri/src/import.rs`, `export.rs` | CSV and Excel |
| `src-tauri/src/lib.rs` | Commands the interface can call |
| `src/app/store.ts` | Shared state; every change goes through here |
| `src/app/i18n.ts`, `src-tauri/src/lang.rs` | Texts in English and German |
| `src-tauri/src/idle.rs` | Time without keyboard or mouse |
| `src/app/mini.ts`, `src-tauri/src/mini.rs` | The corner widget: what it shows, and shrinking the window |
| `src/app/clock.ts` | The band that shows, pauses and stops the clock |
| `src/app/day.ts`, `row.ts`, `ruler.ts` | Day sheet |
| `src/app/timesheet.ts`, `projects.ts`, `import.ts` | The other tabs |
| `src/styles/` | The design system, explained in [DESIGN.md](DESIGN.md) |

## License

[MIT](LICENSE). The Barlow font in `src/fonts/` has its own license, the SIL Open Font License.
