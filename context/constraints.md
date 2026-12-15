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
- Colour roles (`theme.rs`): `accent` = the main action and everything that is fine (the user picks the colour), `bad` (red) = deleting, errors and failed files, `warn` (amber) = warnings and refused destinations, `traces` = one colour per ticked folder, shared by its box, row, trace and PC row. Other buttons are neutral outlines.
- Text on a panel reaches 4.5:1 in both themes and with every accent (unit test `text_is_readable`); disabled text is the exception.
- Phones are chosen with chips in the phone panel's header, only with 2+ phones.
- Two ticked phone folders never use the same or a nested PC folder. Checked when settings change (`Settings::changed`) and again in the engine (`sync::prepare`).
- What the Sync page says in each state is decided in `readout.rs`, not in the page. Nothing moves when no data flows.

### Look (user's rules, 2026-12-15)

Look, wording and motion: `context/designs/2026-12-14-futuristic-ui-mockup.html`.

- Only the window is frosted. **Never a glass surface on another glass surface**: file trees, control band, hub, settings and dialogs are opaque.
- File trees have a solid background, for contrast.
- Show only what matters, with subtle animation throughout. Transparency and animations can each be turned off in Settings ([[settings]]).
- An idle window costs under 1 % of the CPU, and nothing when it is minimized ([[traces]]).

## Must-not-break rules

- **The only phone write is the Storage delete list** (`rm -rf` per item via shell), gated by the confirmation using `needs_pull` at the place each folder's route sends its files (`storage::backup`). Keep it that way.
- Partial downloads go to `<name>.rdp-part`, get the phone mtime, then rename. Never leave a half file under the real name.
- Copied files must carry the phone mtime, or the next sync re-downloads them.
- GUI tests: never use `SetCursorPos`/`mouse_event` synthetic input. [[testing]]
