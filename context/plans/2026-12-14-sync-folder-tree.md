# Sync folder tree and pre-sync estimate Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace the single phone-folder picker on the Sync page with a lazy checkbox tree of `/sdcard`, mirror every ticked folder under one PC folder, and show an automatic pre-sync estimate (files, GB, ETA) in the bottom card.

**Architecture:** Pure selection/tree logic lives in a new `src/tree.rs` (testable, no GPUI). The sync engine takes a list of folders relative to `/sdcard` and a `dry_run` flag; a dry run stops after `needs_pull` in a new `Phase::Estimated`. The UI keeps every USB operation serialized through one `tick` in the existing 250 ms poll loop: folder listings, a debounced estimate, and a queued sync run only when nothing else holds the phone.

**Tech Stack:** Rust 2024, GPUI 0.3, libadb 0.9, `ignore` (already a dependency). No new dependencies.

**Spec:** `context/designs/2026-12-14-sync-folder-tree.md`

## Global Constraints

- Sync never writes or deletes on the phone and never deletes on the PC; the only phone write stays the Storage delete list.
- Only one USB operation at a time: folder listing, estimate, sync, storage scan, delete, connection check.
- Engines run on their own threads and report into `Arc<Mutex<…>>`; the UI polls, never awaits.
- No text inputs; PC folder only via the native dialog.
- Selection = `Vec<String>` of paths relative to `/sdcard` (`storage::ROOT`), no leading/trailing `/`, never `""` (the root itself is not selectable).
- PC path of a phone file = `sync::local_path(pc_dir, rel)` with `rel` relative to `/sdcard`.
- Estimate debounce 1 s. Default rate when no sync was measured: 40 MB/s (`40e6` weighted bytes/s).
- Settings file `%APPDATA%\RustDroidPull\settings.txt`: line 1 selection joined by `\t`, line 2 PC folder, line 3 rate (f64 weighted bytes/s, may be empty).
- Hidden folders (name starting with `.`) are not shown in the tree.
- Never hard-wrap comments or docs; `cargo clippy --all-targets` stays clean.

## Review Focus

- An estimate that fails (folder vanished, phone locked) must not make the app reconnect and re-estimate in a loop: a dry-run error leaves `link` alone and shows the error until the next trigger. Pinned in Task 4 by the `!s.dry_run` guard and the device check in Task 5.
- Changing the selection mid-estimate must never show the stopped run's numbers or its "Stopped… Retry" message/button for the new selection. Pinned in Task 2 (`dry_run_stop_is_silent`) and Task 4 (Retry hidden when `s.dry_run`).
- Pressing "Sync to PC" while an estimate runs must start the sync once the estimate has stopped: not lost, not two USB operations. Pinned in Task 4 (`Next::Sync` in `tick`).
- Old settings: `/sdcard/DCIM`, `/sdcard/DCIM/`, `/sdcard`, `/storage/emulated/0/DCIM`, empty. Expected `["DCIM"]`, `["DCIM"]`, `[]`, `[]`, `[]`, PC folder kept. Pinned in Task 1 (`parse_selection_reads_old_and_new`).
- A ticked folder that no longer exists on the phone: estimate/sync must not crash; it counts 0 files from it (or shows the list error). Device-checked in Task 5.

---

### Task 1: Selection and tree logic (`src/tree.rs`)

**Files:**
- Create: `src/tree.rs`
- Modify: `src/lib.rs` (add `pub mod tree;`)

**Interfaces:**
- Consumes: `storage::covered(list, rel) -> bool`, `storage::add_to_list(list, rel)`, `storage::ROOT`.
- Produces:
  - `#[derive(Clone, Copy, Debug, PartialEq)] pub enum Tick { Off, On, Covered, Partial }`
  - `pub fn tick(selection: &[String], rel: &str) -> Tick`: `On` if `rel` is in the selection; `Covered` if a strict ancestor is; `Partial` if some item is strictly inside `rel`; else `Off`.
  - `pub fn toggle(selection: &mut Vec<String>, rel: &str)`: `On` → remove it; `Off`/`Partial` → `storage::add_to_list`; `Covered` → nothing.
  - `pub struct Row { pub rel: String, pub name: String, pub depth: usize }`
  - `pub fn rows(children: &HashMap<String, Vec<String>>, open: &HashSet<String>) -> Vec<Row>`: depth-first from key `""` (= `/sdcard`), children in stored order, descending only into folders in `open`; top-level folders have depth 0.
  - `pub fn parse_selection(line: &str) -> Vec<String>`: new format (tab-separated rel paths) or an old absolute phone folder; absolute paths keep only those under `storage::ROOT`, stripped of it and of slashes; empty pieces dropped.
  - `pub fn join_selection(selection: &[String]) -> String` (tab join).

- [ ] **Step 1: Write the failing tests** in `src/tree.rs` `#[cfg(test)] mod tests`:

```rust
#[test]
fn tick_and_toggle() {
    let mut sel = vec!["DCIM/Camera".to_string()];
    assert_eq!(tick(&sel, "DCIM"), Tick::Partial);
    assert_eq!(tick(&sel, "DCIM/Camera"), Tick::On);
    assert_eq!(tick(&sel, "DCIM/Camera/2024"), Tick::Covered);
    assert_eq!(tick(&sel, "DCIMX"), Tick::Off);
    toggle(&mut sel, "DCIM/Camera/2024");
    assert_eq!(sel, ["DCIM/Camera"], "covered rows do nothing");
    toggle(&mut sel, "DCIM");
    assert_eq!(sel, ["DCIM"], "ticking a partial folder replaces what is inside");
    toggle(&mut sel, "Download");
    toggle(&mut sel, "DCIM");
    assert_eq!(sel, ["Download"]);
}

#[test]
fn rows_follow_open_folders() {
    let children = HashMap::from([("".to_string(), vec!["DCIM".to_string(), "Music".to_string()]), ("DCIM".to_string(), vec!["Camera".to_string()]), ("Music".to_string(), vec!["Rock".to_string()])]);
    let open = HashSet::from(["DCIM".to_string()]);
    let r: Vec<(String, usize)> = rows(&children, &open).into_iter().map(|r| (r.rel, r.depth)).collect();
    assert_eq!(r, [("DCIM".into(), 0), ("DCIM/Camera".into(), 1), ("Music".into(), 0)]);
}

#[test]
fn parse_selection_reads_old_and_new() {
    assert_eq!(parse_selection("/sdcard/DCIM"), ["DCIM"]);
    assert_eq!(parse_selection("/sdcard/DCIM/"), ["DCIM"]);
    assert!(parse_selection("/sdcard").is_empty());
    assert!(parse_selection("/storage/emulated/0/DCIM").is_empty());
    assert!(parse_selection("").is_empty());
    let sel = vec!["DCIM/Camera".to_string(), "Download".to_string(), "città è".to_string()];
    assert_eq!(parse_selection(&join_selection(&sel)), sel);
}
```

- [ ] **Step 2: Run** `cargo test --lib tree` → FAIL (module/functions missing).
- [ ] **Step 3: Implement** the Interfaces above in `src/tree.rs` (module doc comment, one line) and add `pub mod tree;` to `src/lib.rs`.
- [ ] **Step 4: Run** `cargo test --lib tree` → 3 passed; `cargo clippy --all-targets` → no warnings.
- [ ] **Step 5: Commit** `git add src/tree.rs src/lib.rs` and commit "Add tree module: folder selection, tick states, tree rows, settings line".

### Task 2: Multi-folder, dry-run sync engine (`src/sync.rs`)

**Files:**
- Modify: `src/sync.rs` (`Phase`, `Status`, `scan`, `Job`, `start`, `run`, tests)
- Modify: `examples/pull.rs` (build `dirs` with `tree::parse_selection(&phone_dir)`)
- Modify: `src/main.rs` `fn sync` only to keep compiling: `dirs: tree::parse_selection(&self.phone_dir), pc_dir: Some(pc_dir), dry_run: false` (Task 4 replaces it).

**Interfaces:**
- Consumes: `storage::ROOT`, `tree::parse_selection` (example + temporary main.rs).
- Produces:
  - `Phase::Estimated` (new variant).
  - `Status.dry_run: bool` (copied from the job in `start`); `Status.rate: Option<f64>`: weighted bytes/s `(done_bytes + done_files * FILE_COST) / secs` of the copy phase, set at `Phase::Done` only when the copy took ≥ 5 s.
  - `pub struct Job { pub serial: String, pub dirs: Vec<String>, pub pc_dir: Option<PathBuf>, pub dry_run: bool }`.
  - `pub fn estimate(bytes: u64, files: u64, rate: f64) -> Duration` = `(bytes + files * FILE_COST) / rate` seconds.
  - `pub const DEFAULT_RATE: f64 = 40e6;`

- [ ] **Step 1: Write the failing tests** in `sync::tests`:

```rust
#[test]
fn estimate_weights_files() {
    assert_eq!(estimate(40_000_000, 0, DEFAULT_RATE), Duration::from_secs(1));
    assert_eq!(estimate(0, 625, DEFAULT_RATE).as_secs(), 1, "625 files x 64 KiB ≈ 40 MB");
}

#[test]
fn dry_run_stop_is_silent() {
    let s = Status { dry_run: true, ..Default::default() };
    assert_eq!(stopped(s).message, "");
    let s = Status { total_files: 4, done_files: 1, ..Default::default() };
    assert_eq!(stopped(s).message, "Stopped. 1 of 4 files copied; Retry carries on.");
}
```

`fn stopped(s: Status) -> Status` is the existing stop branch of `start` extracted as a helper that sets `phase = Stopped` and the message (empty for a dry run, no log line).

- [ ] **Step 2: Run** `cargo test --lib sync` → FAIL.
- [ ] **Step 3: Implement.**
  - `scan(conn, dirs: &[String], excludes, status)`: stack starts with `dirs`; phone path of a rel is `format!("{ROOT}/{rel}")`; keys stay relative to `/sdcard`. Exclude matching is unchanged (patterns are bare names or `**/`-anchored).
  - `run`: message while scanning: dry run → `format!("Checking {} folder{}…", n, plural)`, else the existing "Scanning …"; `needs_pull` is skipped (everything counts) when `pc_dir` is `None`; a real run with `pc_dir: None` returns `Err("Choose a PC folder first.")`. Dry run: after computing `todo`/`total`, set `total_files`, `total_bytes`, `phase = Estimated`, clear `message`, log the same "N files on phone, M new/changed" line, return `Ok(())`. Real run unchanged, plus `rate` at Done.
  - Remote path in the copy loop becomes `format!("{ROOT}/{rel}")`.
- [ ] **Step 4: Run** `cargo test` → all pass; `cargo build --examples` compiles; `cargo clippy --all-targets` clean.
- [ ] **Step 5: Commit** `src/sync.rs examples/pull.rs src/main.rs`, message "Sync engine: several folders under /sdcard, dry-run estimate, measured rate".

### Task 3: Backup check against the selection (`src/storage.rs`)

**Files:**
- Modify: `src/storage.rs` `backup` + test `backup_compares_with_the_sync_folder`
- Modify: `src/main.rs` `open_confirm` only to keep compiling: pass `&tree::parse_selection(&self.phone_dir)` (Task 4 replaces it).

**Interfaces:**
- Produces: `pub fn backup(tree: &Node, items: &[String], selection: &[String], pc_dir: Option<&Path>) -> Backup`: a file counts as on the PC iff `covered(selection, rel)` and `!needs_pull(&local_path(pc, rel), size, mtime)`.

- [ ] **Step 1: Update the test**: PC copy now lives at `pc/DCIM/Camera/a.jpg` (mirrored layout); calls become `backup(&root, &items, &["DCIM".into()], Some(&pc))` → `(3, 2, 12)` and examples `["DCIM/Camera/b.jpg", "x.bin"]`; `None` PC → `missing == 3`; selection `["DCIMX"]` → `missing == 3`; selection `["DCIM/Camera", "x.bin"]` with no `x.bin` on PC → `missing == 2`.
- [ ] **Step 2: Run** `cargo test --lib storage` → FAIL (signature/layout).
- [ ] **Step 3: Implement** the new `backup`; drop the old prefix stripping.
- [ ] **Step 4: Run** `cargo test` → pass; clippy clean.
- [ ] **Step 5: Commit** `src/storage.rs src/main.rs`, message "Delete backup check: judge PC copies by the sync selection".

### Task 4: Tree UI, selection state, serialized USB queue (`src/main.rs`)

**Files:**
- Modify: `src/main.rs` (state, `new`, `save`, `phones_seen`, `check_connection`, `running`, poll loop, `browse` → `list`, `use_as_source` → `add_to_sync`, `open_confirm`, `sync`, render of the Sync card; remove `Browser`)

**Interfaces:**
- Consumes: everything from Tasks 1–3.
- Produces (fields on `RustDroidPull`): `selection: Vec<String>`, `children: HashMap<String, Vec<String>>`, `open: HashSet<String>`, `expand: Vec<String>` (folders waiting to be listed), `listing: bool`, `list_error: Option<String>`, `next: Option<Next>`, `rate: Option<f64>`; `enum Next { Estimate(Instant), Sync }`. Methods: `fn tick(&mut self, cx)`, `fn list(&mut self, rel: String, cx)`, `fn estimate(&mut self, cx)`, `fn schedule_estimate(&mut self)`, `fn add_to_sync(&mut self, cx)`. Remove `phone_dir`, `browser`, `Browser`.

- [ ] **Step 1: State and settings.** `new` reads line 1 with `tree::parse_selection`, line 2 PC folder, line 3 `rate` (`parse::<f64>().ok()`); `save` writes `"{join_selection}\n{pc}\n{rate or empty}\n"`.
- [ ] **Step 2: Serialized queue.** `fn busy(&self) -> bool { self.running() || self.listing || self.check.is_some() }`. Poll loop calls `this.tick(cx)` every iteration. `tick` returns unless `!busy && link == Connected`; then, in order: pop `expand` → `list(rel)`; else `Next::Sync` → take it, `sync(cx)`; else `Next::Estimate(at)` with `Instant::now() >= at` → take it, `estimate(cx)`. The 2 s watcher skips while `listing` (replaces the `browser.loading` check).
- [ ] **Step 3: Listing.** `list(rel)` = old `browse` body on `format!("{ROOT}/{rel}")` (or `ROOT` for `""`): sets `listing`, stores subfolder names not starting with `.`, sorted case-insensitively, in `children[rel]`; on error sets `list_error` and `link = Searching`.
- [ ] **Step 4: Triggers.** `schedule_estimate`: if the running sync is a dry run, `sync::stop`; unless `next == Some(Sync)`, set `next = Some(Estimate(now + 1 s))`. Call it on: toggle, PC folder chosen, `check_connection` → `Connected` (also push `""` to `expand` if `children` lacks it). Clear `children`, `open`, `expand`, `list_error` where `browser = None` was set on phone change / no phone. `estimate`: empty selection → reset `status` to default and return; else `sync::start(Job { dirs: selection, pc_dir, dry_run: true })`.
- [ ] **Step 5: Tree render** replacing the "Phone folder" field, Browse button and browser list: label "Phone folders", then a bordered list (`max_h(px(280.))`, scroll) of `tree::rows`: indent `depth * 16 px`; arrow `▾`/`▸` when `children.get(rel).is_none_or(|c| !c.is_empty())`, else a blank of the same width; checkbox glyph by `tree::tick`: `On` ☑ accent, `Covered` ☑ muted (not clickable), `Partial` ⊟, `Off` ☐; then `📁 name`. Arrow click: if open → remove from `open`; else insert, and if `children` lacks it push to `expand` and, when a dry run is running, `schedule_estimate()` (stops it so the listing can run). Checkbox click: `tree::toggle`, `save`, `schedule_estimate`. Disable both while a real (non-dry-run) sync, scan or delete runs. Show "Loading…" under the root while `""` is unlisted, and `list_error` in BAD. Under the list, muted line: "{n} folder(s) → {PC folder}\\<phone path>" style hint: `"Copied into the PC folder with the same paths, e.g. DCIM\\Camera"`.
- [ ] **Step 6: Buttons.** `copying = s.running && !s.dry_run`. Stop button only when `copying`. While a dry run runs, "Sync to PC" stays enabled; click → `sync::stop(&status)`, `next = Some(Sync)`. Otherwise click → `sync(cx)` as today. `sync` builds `Job { dirs: selection.clone(), pc_dir: Some(pc), dry_run: false }`; `can_sync` also needs a non-empty selection. Retry shown only when `!s.dry_run`. "Choose…" PC enabled when `!copying`. In `render`, reset `link` on `Phase::Error` only when `!s.dry_run`.
- [ ] **Step 7: Storage page.** Button "Use as sync source" → "Add to sync" calling `add_to_sync`: `storage::add_to_list(&mut selection, zoom.join("/"))`, `save`, `schedule_estimate`, `page = Sync`; disabled at the root or when `storage::covered(&selection, here)` (label "In sync selection"). `open_confirm` passes `self.selection.clone()` to `backup`.
- [ ] **Step 8: Verify.** `cargo test`, `cargo clippy --all-targets` clean, `cargo build --release` (close the running app first).
- [ ] **Step 9: Commit** `src/main.rs`, message "Sync page: folder tree with checkboxes, queued listing/estimate/sync".

### Task 5: Bottom card estimate and rate, docs, device check

**Files:**
- Modify: `src/main.rs` (stats in the progress card, rate saving)
- Modify: `context/features/sync.md`, `context/features/delete-list.md`, `context/current-state.md`, `context/architecture.md` (sync section), `README.md` (one migration line), `context/designs/2026-12-14-sync-folder-tree.md` (`status: active`)

- [ ] **Step 1: Card.** `Phase::Scanning` + `s.dry_run`: show `s.message` ("Checking 3 folders…"), stats "–". `Phase::Estimated`: Files `"{total_files}"`, Data `human(total_bytes)`, Speed "–", ETA `"~" + dur(sync::estimate(total_bytes, total_files, self.rate.unwrap_or(sync::DEFAULT_RATE)))`, message `"Ready: {n} new or changed files"`, or "Up to date" when 0. Progress bar 0. Other phases unchanged.
- [ ] **Step 2: Rate.** In `render`, when `shown_running && !running` and `s.phase == Done && !s.dry_run`, if `s.rate` is `Some(r)` set `self.rate = Some(r)` and `save()`.
- [ ] **Step 3: Docs.** Update the listed context files to the new behavior (multi-folder, mirrored layout, estimate, settings format); README: one line "Since v0.x the PC folder mirrors phone paths (`DCIM\Camera`): move existing copies once to avoid re-downloading." Never hard-wrap.
- [ ] **Step 4: Verify.** `cargo test`, `cargo clippy --all-targets`, `cargo build --release`; GUI screenshot with `tools\shot.ps1` showing the tree. Device (if a phone is attached, adb server stopped): tick 2–3 folders → "Checking…" then numbers; sync; selection unchanged → re-trigger by unticking/reticking shows "Up to date"; expand a folder during an estimate; press Sync during an estimate; tick a folder then delete it on the phone and check the estimate does not loop. Record results in `context/current-state.md`.
- [ ] **Step 5: Commit** the touched files, message "Pre-sync estimate in the progress card, measured rate, docs".
