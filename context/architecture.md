---
type: architecture
status: active
area: core
tags:
  - context
---

# Architecture

## Summary

One GPUI binary (`src/main.rs` and one file per page) over three engines in a library (`src/lib.rs`: `adb`, `sync`, `storage`). Everything that can be tested without a window is in the library too (`tree`, `settings`, `readout`, `trace`); the pages only draw what it returns. Engines run on their own threads and report into shared status structs; the UI polls them, never awaits them.

## High-level flow

```
main.rs + *_page.rs (GPUI, UI thread)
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
- `src/sync.rs`: `start(Job, Shared)` (`Job { serial, routes, dry_run }`; a dry run ends in `Phase::Estimated`), `prepare` (clashes, creates the PC folders before the phone is asked anything), `scan`, `plan` (what is missing, folder by folder), `needs_pull`, `pull_file`, `stop`, `estimate`, `DEFAULT_RATE`, `Status` with one `Folder` per route, `live` and `took`. See [[sync]].
- `src/tree.rs`: sync selection (`tick`, `toggle`), `Route { rel, dest }`, `local` (PC path of a phone path), `first_clash`, visible rows (`rows`, `rows_under`, `shown_at`), `assign_colors`, settings line 1. No GPUI.
- `src/settings.rs`: `Settings` (`parse`, `to_text`, `routes`, `changed`, `toggled`), `defaults`, `system_motion`. See [[settings]].
- `src/readout.rs`: what the Sync page says in each state: `readout(View)` for the control band, `phone_note`/`pc_note` per row, `trace` per trace, `size`, `clock`, `Speed` (over the last 2 s).
- `src/trace.rs`: trace geometry. See [[traces]].
- `src/storage.rs`: `start(serial, SharedScan)`, `parse_du`, `parse_df`, `slices`, `hit`, `add_to_list`, `covered`, `backup`, `delete`, `Node::remove`, `stop`, `stop_delete`. See [[storage-chart]], [[delete-list]].
- `src/main.rs`: window `RustDroidPull`, `Page { Sync, Storage, Settings }`, `titlebar()`, `activity()` ([[activity-bar]]), connection (`Link`, `check_connection`), USB queue (`tick`, `Next { Estimate(at), Sync }`), `apply` (the only way settings change).
- `src/sync_page.rs`: phone panel, control band, hub, PC panel, `phone_notice` ([[connection-badge]]), Details dialog. `src/storage_page.rs`, `src/settings_page.rs`: the other pages. `src/theme.rs`: colours, fonts, `button`, `panel`, `dest_button`, `icon!`, `fade_in`. `src/wires.rs`: draws the traces and owns their clock.

## Data flow

- Engine thread owns one adb connection, writes progress into `Arc<Mutex<…>>`.
- UI reads the status each poll tick; user actions call `start`/`stop` functions.
- Settings: `settings.txt` in `paths::config_dir()` (Windows `%APPDATA%\RustDroidPull`, Linux `~/.config/RustDroidPull`), format in [[settings]].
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

- Theme: `theme.rs` builds a `Theme` of colour roles from dark/light and the accent. `render` sets it at its start (`Mode::System` follows `window.appearance()`) in a thread-local that helpers read with `t()`, so their signatures stay theme-free. Sunburst slice hues are the same in both themes.
- Fonts: Onest and Unbounded (OFL) are embedded and loaded at startup. `tnum()` gives changing numbers equal-width digits.
- Window: `WindowBackgroundAppearance::Blurred` plus a half-transparent root colour when `settings.glass`, else opaque. Minimum 940 × 660.
- Title bar: native caption hidden (`TitlebarOptions { appears_transparent: true }`), one 40 px row: icon, name, tabs, activity text, gear, Min/Max/Close (46 px, Segoe Fluent Icons glyphs). Empty parts are `WindowControlArea::Drag` and caption buttons `Min/Max/Close`, so Windows hit-testing (Snap Layouts, double-click maximise) stays native.
- Sync page layout: two zones around a 112 px band; panels 52 % of the width (480 to 720 px); the hub is centred in the free space to their right. While laying out, ports, hub and tree areas store their bounds (`ports`, `hub_bounds`, `phone_clip`, `pc_clip`); the traces are painted from them afterwards, since GPUI lays out everything before painting anything.
- Linux (`const LINUX`): client-side decorations; `drag_area` moves the window and maximizes on double-click, caption buttons have click handlers, `resize_handle` strips cover the edges that are not tiled, icons are SVGs from `assets/icons/`. See [[ADR-008-linux-window-and-usb-access]].
- Everything readable sits on an opaque `panel()`.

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
- [[ADR-009-pc-folder-per-phone-folder]]
