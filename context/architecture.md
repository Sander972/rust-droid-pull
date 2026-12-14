---
type: architecture
status: active
area: core
tags:
  - context
---

# Architecture

## Summary

One GPUI binary (`src/main.rs`) over three engines in a library (`src/lib.rs`: `adb`, `sync`, `storage`, plus the pure `tree` helpers). Engines run on their own threads and report into shared status structs; the UI polls them, never awaits them.

## High-level flow

```
main.rs (GPUI, UI thread)
  ├─ _watch (2 s, idle) → adb::list_phones + adb_server_running → check_connection
  ├─ _poll (250 ms)     → reads Arc<Mutex<Status|Scan|Deletion>> → redraw
  └─ buttons → sync::start / storage::start / storage::delete (spawn thread)
                    └─ tokio current-thread runtime → adb (libadb over nusb USB)
```

## Major modules

- `src/adb.rs`
  - `list_phones`: USB discovery via nusb, never claims the interface.
  - `adb_server_running`: probes `127.0.0.1:5037`.
  - `connect` / `connect_watched`: typed `ConnectError::{InUse, Failed}`; `WatchedKey` wraps `AdbKey` and flags when the phone shows "Allow USB debugging?".
  - `host_key`: creates/loads `adbkey` itself ([[known-issues]]).
  - `shell`, `device_name`, `list_dir` (sync `list_v2`; follows symlinked folders via trailing `/`, skips symlinks and special files).
- `src/sync.rs`: `start(Job, Shared)` (`Job { dirs, pc_dir, dry_run }`, folders relative to `/sdcard` mirrored under the PC folder; a dry run ends in `Phase::Estimated`), `scan`, `needs_pull`, `pull_file`, `stop`, `estimate`, `DEFAULT_RATE`, `Status::progress/speed/eta`, `Status.rate`. See [[sync]].
- `src/tree.rs`: sync selection (`tick`, `toggle`), visible tree `rows`, settings line 1 (`parse_selection` reads old and new format, `join_selection`). No GPUI.
- `src/storage.rs`: `start(serial, SharedScan)`, `parse_du`, `parse_df`, `slices`, `hit`, `add_to_list`, `covered`, `backup`, `delete`, `Node::remove`, `stop`, `stop_delete`. See [[storage-chart]], [[delete-list]].
- `src/main.rs`: window `RustDroidPull`, `Page { Sync, Storage }`, all rendering, settings, `badge()`, folder tree state (`selection`, `children`, `open`, `expand`), USB queue (`tick`, `Next { Estimate(at), Sync }`). See [[connection-badge]].

## Data flow

- Engine thread owns one adb connection, writes progress into `Arc<Mutex<…>>`.
- UI reads the status each poll tick; user actions call `start`/`stop` functions.
- Settings: `%APPDATA%\RustDroidPull\settings.txt` (line 1 selected phone folders relative to `/sdcard`, tab-separated, an old absolute `/sdcard/...` folder also reads; line 2 PC folder; line 3 measured sync rate in weighted bytes/s, may be empty; line 4 theme `system`/`light`/`dark`, missing = system).
- Excludes: `DEFAULT_EXCLUDES` in `sync.rs`, or `exclude.txt` next to the exe (replaces them).

## Runtime boundaries

- **UI thread**: GPUI only. Never awaits engines.
- **Engine threads**: one per operation, each with a tokio current-thread runtime.
- **Cancellation**: `cancel: Arc<AtomicBool>` inside each status, set by `sync::stop`, `storage::stop`, `storage::stop_delete`; checked per folder and per chunk/item.
- **UI loops**:
  - `_poll` (250 ms): calls `tick` (starts the next queued USB job when nothing holds the phone: folder listing, then requested sync, then due estimate) and redraws while sync, scan, delete or a connection check runs, until one frame has shown the end state (`shown_running`).
  - `_watch` (2 s, idle only, skipped while a folder listing runs): `list_phones` + `adb_server_running`; `phones_seen` decides whether to `check_connection`.
- **USB claim**: only one of sync (or estimate) / scan / delete / folder listing / connection check at a time (`busy()`; `running()` covers the three engines). Connection state = `Link` + in-flight `check: Option<Task>` (dropping the task cancels it and frees the USB claim) + `prompted` flag.

## Important tradeoffs

- Direct USB (no adb server) → no external binary, but conflicts with a running adb server: [[ADR-001-libadb-direct-usb]].
- No hashing for change detection → fast, misses same-size same-mtime edits: [[ADR-003-change-detection-size-mtime]].
- No text inputs → no component library needed: [[ADR-002-gpui-no-text-inputs]].

## Related decisions

- [[ADR-001-libadb-direct-usb]]
- [[ADR-002-gpui-no-text-inputs]]
- [[ADR-003-change-detection-size-mtime]]
- [[ADR-004-one-way-sync-single-phone-write]]
- [[ADR-005-storage-scan-du-then-walk]]
- [[ADR-006-delete-list-backup-check]]
