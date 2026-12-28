# Stint

Desktop time tracker: Tauri 2 (Rust, SQLite) with an Angular interface. `README.md` explains the
behaviour and where the code is; read `DESIGN.md` before changing anything visible.

## Commands

```bash
npm install
npm run app                      # run it, reloads as you edit
npm test                         # interface tests
npm run build                    # needed once before the Rust tests
cd src-tauri && cargo test       # Rust tests
npm run app:build                # installer
```

Run both test suites before committing. A push to `main` also builds, installs and starts the app on
Windows (`.github/workflows/windows.yml`).

**`npm run app` uses the same database as the installed app.** Never delete or reset it. Before trying
something that changes stored data, ask the user to close Stint and copy the data folder (see README).

## Rules

- **Light app.** Ask before adding a dependency, in npm or Cargo.
- **Two languages.** Every text exists in English and German: `src/app/i18n.ts` in the interface,
  `t!("English", "Deutsch")` in Rust. German uses "du".
- **Time is never counted in memory.** Starting writes a segment without an end, stopping fills it in.
  `db.rs` never reads the clock; callers pass `now`, which is how the tests control time.
- **All changes go through `Store.run()`** in `src/app/store.ts`, which calls Rust and reloads.
- **A new command** needs a `#[tauri::command]` in `lib.rs` and an entry in `generate_handler!`. A new
  Tauri or plugin permission goes in `src-tauri/capabilities/default.json`.
- **The database is on people's computers.** Schema changes must keep existing data working. Don't
  change `identifier` in `tauri.conf.json`: the data folder is named after it.
- **Exports must import again.** If you change columns in `export.rs`, check `import.rs` and its tests.
- **Design.** Use the tokens in `src/styles/tokens.css`, not raw values. Amber only means the clock is
  running. One primary button per screen. Light mode only, no gradients or shadows.
- Fix a bug with a test that fails without the fix.

## Release

Set the version in `package.json`, `src-tauri/tauri.conf.json` and `src-tauri/Cargo.toml`, push, then
create a release with the tag `vX.Y.Z` on GitHub. The installer is added when the build passes.
