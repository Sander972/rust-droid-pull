---
type: feature
status: active
area: sync
tags:
  - context
  - feature
---

# Sync (phone folders → PC folder)

## Summary

One-way incremental copy of the phone folders ticked in a folder tree of `/sdcard` into one PC folder, mirrored by their path relative to `/sdcard` (`/sdcard/DCIM/Camera` → `<PC>\DCIM\Camera`), with an automatic pre-sync estimate, progress, speed, ETA, retry and Stop.

## Status

Single-folder sync done and device-verified (except cable unplug mid-sync and Stop). Folder tree, multi-folder mirrored sync and estimate built and device-verified 2026-12-14 ([[current-state]]).

## Key files

- `src/sync.rs` (engine, unit tests), `src/tree.rs` (selection, tick states, tree rows, settings line, unit tests), `examples/pull.rs` (headless run), `src/main.rs` (Sync page)

## Behavior

- `start(Job, Shared)`: own thread, tokio current-thread runtime, reports into `Arc<Mutex<Status>>`. `Job { serial, dirs, pc_dir, dry_run }`: `dirs` relative to `/sdcard`; `pc_dir: None` is allowed only for a dry run (everything counts as new).
- `scan`: walks every folder of `dirs` with `adb::list_dir`, pruning excluded folders; `Remote` keys are relative to `/sdcard`, so `local_path(pc_dir, rel)` mirrors the phone layout.
- Dry run (the estimate): stops after `needs_pull`, sets `total_files` / `total_bytes`, ends in `Phase::Estimated`. A stopped dry run ends silently (no message, no Retry). A dry-run error never resets the connection badge.
- `estimate(bytes, files, rate)` = `(bytes + files * FILE_COST) / rate`; rate = the last real sync's measured weighted bytes/s (`Status.rate`, set at Done when copying took at least 5 s, saved in settings), else `DEFAULT_RATE` 40 MB/s.
- `needs_pull`: path + size + mtime within 2 s ([[ADR-003-change-detection-size-mtime]]).
- `pull_file`: streams `recv_start`/`recv_next` into `<name>.rdp-part`, sets phone mtime, renames.
- First connection of a run (sync and estimate, Windows and Linux): `connect_patiently` tries `CONNECT_TRIES = 10` times, `CONNECT_WAIT` 1.5 s apart (~14 s), showing "The phone did not answer, trying again…". Not for `ConnectError::InUse` (waiting does not free the phone). `NoPermission` is retried, because udev may set the permission a moment after the phone is back. Reason and numbers: [[known-issues]].
- Retry of a file: `RETRIES = 3`, 2 s / 4 s backoff, fresh connection after each failure. Reconnect fails → run stops with "Lost the phone…". Failed files are listed; **Retry** reruns the sync (copies only what is missing).
- Stop: `sync::stop` sets `cancel`; checked per folder in scan and per chunk in `pull_file` (the `.rdp-part` is removed). Ends in `Phase::Stopped`, "Stopped: N of M files copied"; **Retry** resumes.
- Progress/speed/ETA weight each file by `FILE_COST` (64 KiB).
- Excludes (gitignore syntax, matched against paths relative to `/sdcard`), `DEFAULT_EXCLUDES`: `node_modules/`, `build/`, `logs/`, `*.tmp`, `*.log`, `**/.*`, `**/.trashed-*`, `**/.thumbnails/`. `exclude.txt` next to the program, on Linux also in `~/.config/RustDroidPull`, replaces the list.
- Symlinks and special files on the phone are skipped; symlinked folders are followed.

## UI (Sync page)

- Folder tree: lazy, one `list_dir` per expanded folder, cached until the phone goes away or changes; hidden folders not shown; `/sdcard` itself is not a row. Checkbox states, drawn as a box (☑/☐ glyphs render as colour emoji on Windows and ignore the text colour): filled ✓ = ticked, dimmed filled ✓ = inside a ticked folder (not clickable), outlined – = something inside is ticked, empty box = off. Ticking a folder drops ticked folders inside it.
- All USB work runs one at a time through `tick` in the 250 ms poll: pending folder listings first, then a requested sync, then a due estimate.
- Estimate: 1 s after a tick change, a PC folder change or the phone becoming Connected; a new trigger stops a running estimate. Expanding an unlisted folder during an estimate stops it, lists, then estimates again.
- Bottom card: "Checking N folders…" with "–" stats, then Files, Data, ETA "~2m 5s", "Ready: N new or changed files" or "Up to date".
- **Sync to PC** during an estimate stops it and starts the sync once the phone is free. Tree and **Choose…** are disabled during a real sync, a storage scan or a delete.

## Edge cases

- Unreadable phone folders list as empty: files silently skipped ([[known-issues]]).
- Windows-invalid filename → `File::create` fails → file listed as failed.
- `Phase::Error` of a real sync → link resets to `Searching`; of an estimate → error shown, link unchanged (no reconnect loop).
- A ticked folder that no longer exists on the phone: listed as empty (0 files) or the list error is shown.
- A ticked folder deleted on the phone disappears from the tree but stays in the selection (counted as 0 files, cannot be unticked from the tree).
- PC copies made by the old single-folder pair are not migrated: the user moves them once into `<PC>\<phone path>`.

## Non-goals

- Removable SD card (`/storage/XXXX-XXXX`) or anything outside `/sdcard`.
- A different PC folder per phone folder.
- Picking single files, or unticking a subfolder inside a ticked folder.
- Reusing the estimate's scan for the sync (the sync rescans).
- Automatic migration of PC copies made with the old single-folder pair.

## Open questions

- Same path + same size → stamp mtime instead of downloading? Awaiting user ([[current-state]]).
- Retry only on connection errors?

## Related decisions

- [[ADR-003-change-detection-size-mtime]], [[ADR-004-one-way-sync-single-phone-write]], [[ADR-007-multi-folder-sync-mirrored-layout]] (several folders, mirrored PC layout, pre-sync estimate)
