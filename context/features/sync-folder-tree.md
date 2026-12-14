---
type: feature
status: planned
area: sync
tags:
  - context
  - feature
---

# Sync folder tree and pre-sync estimate (design, 2026-12-14)

## Intent

The user wants to pick several phone folders to sync with a few clicks, from a minimal but complete folder tree of the phone (expand arrows, folder icons, like a file explorer sidebar), and to see before syncing how many files and how many GB will be copied, and roughly how long it will take.

## Goals

- Sync page: the "Phone folder" field + Browse list is replaced by a lazy folder tree of `/sdcard` with a checkbox per folder; any number of folders can be ticked.
- One PC folder; each ticked phone folder is mirrored under it by its path relative to `/sdcard` (`/sdcard/DCIM/Camera` → `<PC>\DCIM\Camera`).
- The bottom card shows, before a sync, the files and bytes that are new/changed and an estimated ETA, computed automatically.

## Non-goals

- Removable SD card (`/storage/XXXX-XXXX`) or anything outside `/sdcard`.
- A different PC folder per phone folder.
- Picking single files, or unticking a subfolder inside a ticked folder.
- Reusing the estimate's scan for the sync (the sync rescans; ponytail: costs a few seconds per run, cache the `Remote` if that hurts).
- Automatic migration of existing PC copies made with the old single-folder pair (the user moves them once by hand).

## Anti-goals

- Any write on the phone, or any delete on the PC ([[constraints]]).
- Two USB operations at once.
- An estimate that silently shows numbers for a selection that is no longer the current one.

## Approaches considered

- PC side: (1) one PC folder mirroring phone paths, (2) one PC folder per phone folder, (3) flatten to the folder's last name. **Picked (1)**: one picker, no name collisions, no text inputs ([[ADR-002-gpui-no-text-inputs]]), simple backup check. (2) needs a picker per row and more settings; (3) collides on equal names.
- Estimate trigger: (1) automatic dry run ~1 s after the selection settles, restarted on change, (2) a "Check" button, (3) scan on Sync then ask to confirm. **Picked (1)**: matches "pick easily", no extra click, numbers never stale. (2) goes stale silently; (3) shows the estimate only after committing.

## Design

### Tree (`src/main.rs`)

- Rows: indent per depth, ▸/▾ toggle, checkbox, 📁 name. Top level = children of `/sdcard`; `/sdcard` itself is not a row and cannot be ticked.
- Lazy: expanding a folder lists its subfolders with `adb::list_dir` (same as `browse` today); cached per path while the phone stays connected, cleared on disconnect or phone change. Hidden folders (`.name`) are not shown, since the default excludes skip them anyway.
- Selection is `Vec<String>` of paths relative to `/sdcard`, kept minimal with the existing `storage::covered` / `storage::add_to_list` (ticking a folder drops ticked folders inside it). Folders inside a ticked folder show as ticked and disabled. A folder with ticked folders below it shows a partial mark (–).
- Expanding a folder while an estimate runs stops the estimate, lists the folder, then the estimate restarts. Expanding is disabled during a real sync, storage scan or delete.
- Storage page "Use as sync source" becomes "Add to sync" (adds the zoomed folder to the selection).

### Engine (`src/sync.rs`)

- `Job { serial, dirs: Vec<String>, pc_dir, dry_run: bool }`. `run` connects once, scans each dir, keys the `Remote` by path relative to `/sdcard`, so `local_path(pc_dir, rel)` mirrors automatically. Excludes keep working (gitignore patterns used are anchored with `**/` or are bare names).
- `dry_run`: stop after `needs_pull`, set `total_files` / `total_bytes`, end in a new `Phase::Estimated`. Cancel uses the existing `cancel` flag.
- `pub fn estimate(bytes, files, speed) -> Duration` = `(bytes + files * FILE_COST) / speed`. Speed = last real sync's average, saved in settings; default 40 MB/s (measured on the OnePlus 8 Pro).

### Auto estimate

- Triggers: selection change, PC folder change, phone becomes Connected. Debounced 1 s; starts only when idle, connected, a PC folder and at least one folder are chosen. A trigger during a running estimate cancels it and reschedules.
- No PC folder chosen: estimate counts everything (all files are new).

### Bottom card

- Estimating: message "Checking 3 folders…", stats "–".
- Estimated: Files "1 240", Data "3.8 GB", Speed "–", ETA "~2 min"; message "Ready: 1 240 new or changed files". Nothing to copy: "Up to date".
- Sync starts: stats switch to the existing live `done / total` progress.

### Settings (`%APPDATA%\RustDroidPull\settings.txt`)

- Line 1: selected folders, tab-separated, relative to `/sdcard`. Line 2: PC folder (unchanged). Line 3: last sync speed in bytes/s.
- An old line 1 (`/sdcard/DCIM`) reads as the one-item selection `DCIM`, so old settings load without loss; only the PC layout changes.

### Storage delete backup check

- `storage::backup(tree, items, selection, pc_dir)`: a file counts as on the PC when `covered(selection, rel)` and `!needs_pull(local_path(pc, rel), …)`. Simpler than today's phone-folder prefix stripping.

## Tests

- Unit: settings parse (old and new format), `estimate`, `backup` with a multi-folder selection, selection add/cover rules.
- Device: tick 2–3 folders, see estimate, sync, re-check shows "Up to date"; expand during estimate; Stop during estimate.

## Left to the builder

- Exact row styling, checkbox glyphs, and the debounce timer mechanism (GPUI `Timer` in a spawned task is fine).
- README note telling users to move existing copies into `<PC>\<phone path>` once.
