---
type: feature
status: active
area: sync
tags:
  - context
  - feature
---

# Sync (phone folders → PC folders)

## Summary

One-way incremental copy of the phone folders ticked in a folder tree of `/sdcard`, each into its own PC folder or into the default one at its phone path, with an automatic pre-sync estimate, progress per folder, speed, time left, retry and Stop.

## Status

Built and device-verified ([[current-state]]), except pulling the cable mid-sync.

## Key files

- `src/sync.rs` (engine), `src/tree.rs` (selection, routes, tree rows), `src/readout.rs` (wording), `src/sync_page.rs` (the page), `examples/pull.rs` (headless run)

## Behavior

- `start(Job, Shared)`: own thread, tokio current-thread runtime, reports into `Arc<Mutex<Status>>`. `Job { serial, routes, dry_run }`, one `Route { rel, dest }` per ticked folder. What is inside the phone folder lands directly in `dest`.
- `prepare` (real sync only, before the phone is contacted): refuses clashing routes, then creates every PC folder. If one cannot be created: "Cannot use X. Connect the drive or pick another folder."
- `scan`: walks every ticked folder with `adb::list_dir`, pruning excluded folders; `Remote` keys are relative to `/sdcard`. `plan` then lists what is missing, folder by folder, and fills `Status.folders`.
- Dry run (the estimate): stops after `needs_pull`, sets `total_files` / `total_bytes`, ends in `Phase::Estimated`. A stopped dry run ends silently (no message, no Retry). A dry-run error never resets the connection badge.
- `estimate(bytes, files, rate)` = `(bytes + files * FILE_COST) / rate`; rate = the last real sync's measured weighted bytes/s (`Status.rate`, set at Done when copying took at least 5 s, saved in settings), else `DEFAULT_RATE` 40 MB/s.
- `needs_pull`: path + size + mtime within 2 s ([[ADR-003-change-detection-size-mtime]]).
- `pull_file`: streams `recv_start`/`recv_next` into `<name>.rdp-part`, sets phone mtime, renames.
- First connection of a run (sync and estimate, Windows and Linux): `connect_patiently` tries `CONNECT_TRIES = 10` times, `CONNECT_WAIT` 1.5 s apart (~14 s), showing "The phone did not answer, trying again…". Not for `ConnectError::InUse` (waiting does not free the phone). `NoPermission` is retried, because udev may set the permission a moment after the phone is back. Reason and numbers: [[known-issues]].
- After a failed file the PC folder is checked: if it is gone (drive unplugged) the run stops at once and names it, instead of failing every file.
- Retry of a file: `RETRIES = 3`, 2 s / 4 s backoff, fresh connection after each failure. Reconnect fails → run stops with "Lost the phone…". Failed files are listed; **Retry** reruns the sync (copies only what is missing).
- Stop: `sync::stop` sets `cancel`; checked per folder in scan and per chunk in `pull_file` (the `.rdp-part` is removed). Ends in `Phase::Stopped`, "Stopped: N of M files copied"; **Resume** carries on.
- Progress/speed/ETA weight each file by `FILE_COST` (64 KiB).
- Excludes (gitignore syntax, matched against paths relative to `/sdcard`), `DEFAULT_EXCLUDES`: `node_modules/`, `build/`, `logs/`, `*.tmp`, `*.log`, `**/.*`, `**/.trashed-*`, `**/.thumbnails/`. `exclude.txt` next to the program, on Linux also in `~/.config/RustDroidPull`, replaces the list.
- Symlinks and special files on the phone are skipped; symlinked folders are followed.

## UI (Sync page)

- Phone panel: lazy folder tree, one `list_dir` per expanded folder, cached until the phone goes away or changes; hidden folders not shown; `/sdcard` itself is not a row. Boxes: coloured = ticked, tinted = inside a ticked folder (not clickable), dash = something inside is ticked. Ticking a folder drops ticked folders inside it. A ticked folder takes the least used trace colour and keeps it until it is unticked.
- PC panel: one row per ticked folder. The path is one button that opens the folder dialog, the arrow goes back to the default, `NEW` = the PC folder does not exist yet. Opening a row lists its real subfolders from the disk.
- Control band: wording, button and hub for every state are one table in `readout.rs` (from the plan, Task 4), one test per row. **Details** (after failures) lists failed files and the log.
- All USB work runs one at a time through `tick` in the 250 ms poll: pending folder listings first, then a requested sync, then a due estimate.
- Estimate: 1 s after a tick or destination change, or when the phone connects; a new trigger stops a running estimate. **Check again** asks for one at once. Expanding an unlisted folder during an estimate stops it, lists, then estimates again.
- **Sync to PC** during an estimate stops it and starts the sync once the phone is free. Ticks and destinations are frozen during a real sync; folders already listed can still be opened.
- Lines between the two trees: [[traces]].

## Edge cases

- Unreadable phone folders list as empty: files silently skipped ([[known-issues]]).
- Windows-invalid filename → `File::create` fails → file listed as failed.
- `Phase::Error` of a real sync → link resets to `Searching`; of an estimate → error shown, link unchanged (no reconnect loop).
- A ticked folder that no longer exists on the phone: listed as empty (0 files) or the list error is shown.
- A ticked folder deleted on the phone disappears from the tree but stays in the selection (counted as 0 files, cannot be unticked from the tree).
- PC copies made by the old single-folder pair are not migrated: the user moves them once into `<PC>\<phone path>`.

## Non-goals

- Removable SD card (`/storage/XXXX-XXXX`) or anything outside `/sdcard`.
- Moving files already on the PC when a destination changes.
- Picking single files, or unticking a subfolder inside a ticked folder.
- Reusing the estimate's scan for the sync (the sync rescans).
- Automatic migration of PC copies made with the old single-folder pair.

## Open questions

- Same path + same size → stamp mtime instead of downloading? Awaiting user ([[current-state]]).
- Retry only on connection errors?

## Related decisions

- [[ADR-003-change-detection-size-mtime]], [[ADR-004-one-way-sync-single-phone-write]], [[ADR-007-multi-folder-sync-mirrored-layout]] (several folders, pre-sync estimate), [[ADR-009-pc-folder-per-phone-folder]]
