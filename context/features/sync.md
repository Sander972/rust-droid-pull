---
type: feature
status: active
area: sync
tags:
  - context
  - feature
---

# Sync (phone folder → PC folder)

## Summary

One-way incremental copy of a phone folder to a PC folder with progress, speed, ETA, retry and Stop.

## Status

Done, device-verified (except cable unplug mid-sync and Stop). See [[current-state]].

## Key files

- `src/sync.rs` (engine, unit tests), `examples/pull.rs` (headless run), `src/main.rs` (Sync page)

## Behavior

- `start(Job, Shared)`: own thread, tokio current-thread runtime, reports into `Arc<Mutex<Status>>`.
- `scan`: walks folders with `adb::list_dir`, pruning excluded folders.
- `needs_pull`: path + size + mtime within 2 s ([[ADR-003-change-detection-size-mtime]]).
- `pull_file`: streams `recv_start`/`recv_next` into `<name>.rdp-part`, sets phone mtime, renames.
- Retry: `RETRIES = 3`, 2 s / 4 s backoff, fresh connection after each failure. Reconnect fails → run stops with "Lost the phone…". Failed files are listed; **Retry** reruns the sync (copies only what is missing).
- Stop: `sync::stop` sets `cancel`; checked per folder in scan and per chunk in `pull_file` (the `.rdp-part` is removed). Ends in `Phase::Stopped`, "Stopped: N of M files copied"; **Retry** resumes.
- Progress/speed/ETA weight each file by `FILE_COST` (64 KiB).
- Excludes (gitignore syntax), `DEFAULT_EXCLUDES`: `node_modules/`, `build/`, `logs/`, `*.tmp`, `*.log`, `**/.*`, `**/.trashed-*`, `**/.thumbnails/`. `exclude.txt` next to the exe replaces the list.
- Symlinks and special files on the phone are skipped; symlinked folders are followed.

## Edge cases

- Unreadable phone folders list as empty: files silently skipped ([[known-issues]]).
- Windows-invalid filename → `File::create` fails → file listed as failed.
- `Phase::Error` → link resets to `Searching`.

## Open questions

- Same path + same size → stamp mtime instead of downloading? Awaiting user ([[current-state]]).
- Retry only on connection errors?

## Related decisions

- [[ADR-003-change-detection-size-mtime]], [[ADR-004-one-way-sync-single-phone-write]], [[ADR-007-multi-folder-sync-mirrored-layout]] (planned: several folders, mirrored PC layout, pre-sync estimate)
