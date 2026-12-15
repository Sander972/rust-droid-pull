---
type: constraint
status: active
area: project
tags:
  - context
---

# Constraints

## Product constraints

- Sync is one-way phone → PC. Never writes or deletes on the phone, never deletes on the PC; overwrites a PC copy whose size/mtime differs. [[ADR-004-one-way-sync-single-phone-write]]
- Scope is GUI sync (+ Storage page). No backup CLI / snapshots.

## Technical constraints

- Rust 2024, GPUI 0.3, libadb 0.9. No new dependencies without a reason (storage work was done with none).
- libadb must claim the phone's USB interface: adb server, Android Studio, scrcpy block it. [[ADR-001-libadb-direct-usb]]
- Only one USB operation at a time: sync, estimate, folder listing, storage scan, delete and connection check are serialized (`busy()`, `tick`).
- Engines never run on the UI thread; UI polls, never awaits.
- Keep `adb::host_key` until the libadb key bug is fixed upstream. [[known-issues]]

- Linux: keep `gpui_platform`'s `wayland` and `x11` features for Linux targets in `Cargo.toml`; without them GPUI runs headless with no window and no error.
- Linux: the app only **shows** the udev command, it never runs `sudo` or asks for a password. The command in `src/udev.rs` must contain the rule shipped in `packaging/linux/` (unit test). [[ADR-008-linux-window-and-usb-access]]
- Linux packages are built on Ubuntu 22.04: a newer build system raises the glibc floor (2.35).

## Performance constraints

- No hashing of phone files (would read every file over USB). [[ADR-003-change-detection-size-mtime]]
- Progress/ETA weight each file by `FILE_COST` (64 KiB) so folders of tiny files still move the bar.

## Security constraints

- Reuses adb's own key (`ANDROID_USER_HOME` → `USERPROFILE` → `HOME`, file `adbkey`), so a phone that trusts adb does not re-prompt. On Linux a new `adbkey` is created with mode 0600 (`adb::write_private`).
- Delete path guard: never let an empty or relative-looking path become `rm -rf /sdcard` or a path outside it (`storage::delete`). Paths are single-quoted with escaping (`storage::quote`).

## UX invariants

- No text inputs: phone folders via the folder tree, PC folder via native dialog. [[ADR-002-gpui-no-text-inputs]]
- Every long operation (sync, scan, delete) has a **Stop** replacing its start button.
- The delete confirmation always states whether queued files are on the PC. [[ADR-006-delete-list-backup-check]]
- Colour roles: green = Sync (Sync to PC, ticks, progress), blue = Storage (Scan, Rescan, Add to sync), red = destructive and errors, amber = warnings, neutral outline = secondary actions (Choose, Clear, Stop, Retry, Cancel).
- The Sync page phone row shows only with 2+ phones (the title bar already names the phone).

## Must-not-break rules

- **The only phone write is the Storage delete list** (`rm -rf` per item via shell), gated by the confirmation using `needs_pull` against the Sync selection and PC folder. Keep it that way.
- Partial downloads go to `<name>.rdp-part`, get the phone mtime, then rename. Never leave a half file under the real name.
- Copied files must carry the phone mtime, or the next sync re-downloads them.
- GUI tests: never use `SetCursorPos`/`mouse_event` synthetic input. [[testing]]
