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

- `src/paths.rs`: settings folder (`%APPDATA%` or `$XDG_CONFIG_HOME`/`~/.config`) and path separators for display. `src/udev.rs`: the Linux USB access rule, install and undo commands.
- `src/adb.rs`
  - `list_phones`: USB discovery via nusb, never claims the interface.
  - `adb_server_running`: probes `127.0.0.1:5037`.
  - `connect` / `connect_watched`: typed `ConnectError::{InUse, NoPermission, Failed}` (`NoPermission` only on Linux); `WatchedKey` wraps `AdbKey` and flags when the phone shows "Allow USB debugging?".
  - `host_key`: creates/loads `adbkey` itself ([[known-issues]]).
  - `shell`, `device_name`, `list_dir` (sync `list_v2`; follows symlinked folders via trailing `/`, skips symlinks and special files).
- `src/sync.rs`: `start(Job, Shared)` (`Job { dirs, pc_dir, dry_run }`, folders relative to `/sdcard` mirrored under the PC folder; a dry run ends in `Phase::Estimated`), `scan`, `needs_pull`, `pull_file`, `stop`, `estimate`, `DEFAULT_RATE`, `Status::progress/speed/eta`, `Status.rate`. See [[sync]].
- `src/tree.rs`: sync selection (`tick`, `toggle`), visible tree `rows`, settings line 1 (`parse_selection` reads old and new format, `join_selection`). No GPUI.
- `src/storage.rs`: `start(serial, SharedScan)`, `parse_du`, `parse_df`, `slices`, `hit`, `add_to_list`, `covered`, `backup`, `delete`, `Node::remove`, `stop`, `stop_delete`. See [[storage-chart]], [[delete-list]].
- `src/main.rs`: window `RustDroidPull`, `Page { Sync, Storage }`, all rendering, settings, `badge()`, `activity()` (title-bar activity text + bar, see [[activity-bar]]), folder tree state (`selection`, `children`, `open`, `expand`), USB queue (`tick`, `Next { Estimate(at), Sync }`). See [[connection-badge]].

## Data flow

- Engine thread owns one adb connection, writes progress into `Arc<Mutex<…>>`.
- UI reads the status each poll tick; user actions call `start`/`stop` functions.
- Settings: `settings.txt` in `paths::config_dir()` (Windows `%APPDATA%\RustDroidPull`, Linux `~/.config/RustDroidPull`; line 1 selected phone folders relative to `/sdcard`, tab-separated, an old absolute `/sdcard/...` folder also reads; line 2 PC folder; line 3 measured sync rate in weighted bytes/s, may be empty; line 4 theme `system`/`light`/`dark`, missing = system).
- Excludes: `DEFAULT_EXCLUDES` in `sync.rs`, or `exclude.txt` next to the program, on Linux also in the settings folder (replaces them).

## Runtime boundaries

- **UI thread**: GPUI only. Never awaits engines.
- **Engine threads**: one per operation, each with a tokio current-thread runtime.
- **Cancellation**: `cancel: Arc<AtomicBool>` inside each status, set by `sync::stop`, `storage::stop`, `storage::stop_delete`; checked per folder and per chunk/item.
- **UI loops**:
  - `_poll` (250 ms): calls `tick` (starts the next queued USB job when nothing holds the phone: folder listing, then requested sync, then due estimate) and redraws while sync, scan, delete or a connection check runs, until one frame has shown the end state (`shown_running`).
  - `_watch` (2 s, idle only, skipped while a folder listing runs): `list_phones` + `adb_server_running`; `phones_seen` decides whether to `check_connection`.
- **USB claim**: only one of sync (or estimate) / scan / delete / folder listing / connection check at a time (`busy()`; `running()` covers the three engines). Connection state = `Link` + in-flight `check: Option<Task>` (dropping the task cancels it and frees the USB claim) + `prompted` flag.

## UI theme and title bar

- Theme: `struct Theme` of colour roles (`bg`, `surface`, `line`, `fg`, `muted`, `sync`, `storage`, `bad`, `warn`), `const DARK`/`LIGHT`. `render` picks one at its start from `Mode { System, Light, Dark }` (`System` follows `window.appearance()`, redrawn via `observe_window_appearance`) and stores it in a thread-local that the free helpers (`button`, `field`, `heading`, ...) read with `t()`, so their signatures stay theme-free. Sunburst slice hues are the same in both themes.
- Title bar: native caption hidden (`TitlebarOptions { appears_transparent: true }`), one 40 px row: icon (`assets/icon.png`, embedded), name, version, tabs | centred status ([[connection-badge]]) | [[activity-bar]] text, theme switch, Min/Max/Close (46 px, Segoe Fluent Icons glyphs). Empty parts are `WindowControlArea::Drag` and caption buttons `Min/Max/Close`, so Windows hit-testing (Snap Layouts, double-click maximise) stays native.
- Linux (`const LINUX`): client-side decorations; `drag_area` moves the window and maximizes on double-click, caption buttons have click handlers, `resize_handle` strips cover the edges that are not tiled, icons are SVGs from `assets/icons/`. See [[ADR-008-linux-window-and-usb-access]].
- Flat layout: no cards; sections get `heading(text, colour)` (3 px accent bar), dividers between groups. Buttons are neutral outlines, `accent(button, colour, filled)` gives them their role colour. Only the delete confirmation keeps a raised `surface`.

## Important tradeoffs

- Direct USB (no adb server) → no external binary, but conflicts with a running adb server: [[ADR-001-libadb-direct-usb]].
- No hashing for change detection → fast, misses same-size same-mtime edits: [[ADR-003-change-detection-size-mtime]].
- No text inputs → no component library needed: [[ADR-002-gpui-no-text-inputs]].
- Theme in a thread-local read by `t()` (single UI thread, single window) rather than passed into every helper or a GPUI `Global`: fewer call-site changes, less plumbing.
- Custom title bar rather than the native caption with a dark DWM attribute: only the custom bar frees the old header row.

## Related decisions

- [[ADR-001-libadb-direct-usb]]
- [[ADR-002-gpui-no-text-inputs]]
- [[ADR-003-change-detection-size-mtime]]
- [[ADR-004-one-way-sync-single-phone-write]]
- [[ADR-005-storage-scan-du-then-walk]]
- [[ADR-006-delete-list-backup-check]]
- [[ADR-008-linux-window-and-usb-access]]
