---
type: overview
status: active
area: project
tags:
  - context
---

# Project overview

## Summary

RustDroidPull: native Windows and Linux desktop app (Rust 2024, GPUI 0.3) that copies folders from an Android phone to the PC over USB, each into its own PC folder, one-way and incremental, with progress, speed, ETA and retry. Plus a Storage page: sunburst of `/sdcard` with a delete list. Talks ADB directly over USB (`libadb` 0.9 + `nusb`), no `adb.exe`.

Rust rewrite of the Python web GUI in `android-copy` (fork of chen3feng/android-backup with `webui.py`).

## Goals

- GUI sync phone folder → PC folder: one-way, incremental, resumable, safe partial files. See [[sync]].
- Show what fills the phone and free space by deleting backed-up items. See [[storage-chart]], [[delete-list]].
- Clear connection state with one-click fixes. See [[connection-badge]].

## Non-goals

- android-backup's backup CLI (per-device configs, daily multi-version snapshots with hardlinks): deliberately not ported. Scope agreed with the user: **GUI sync only**.
- Two-way sync, deleting on the PC, writing to the phone outside the delete list. See [[ADR-004-one-way-sync-single-phone-write]].
- App data / system files: adb cannot read them.

## Main user flows

1. Connect phone (USB debugging on) → its folders appear in the phone panel.
2. Sync page: tick phone folders, change where one goes by clicking its path, **Sync to PC**; **Stop** / **Resume** / **Retry**.
3. Storage page: **Scan phone** → sunburst → zoom → **Add to sync**, or add items to the delete list → **Delete all…** → confirm.

## Repo map

| Path | What |
|---|---|
| `src/main.rs`, `src/*_page.rs`, `src/theme.rs`, `src/wires.rs` | GPUI binary: window and state, pages, look, traces |
| `src/lib.rs` | the modules without a window, also for `examples/` |
| `src/settings.rs`, `src/tree.rs`, `src/readout.rs`, `src/trace.rs` | settings, selection and routes, wording, trace geometry + unit tests |
| `src/adb.rs` | USB discovery, connect, key, shell, `list_dir` |
| `src/sync.rs` | sync engine + unit tests |
| `src/storage.rs` | storage scan, sunburst layout, delete list + unit tests |
| `examples/probe.rs`, `examples/pull.rs` | headless device checks |
| `packaging/linux/` | udev rule, menu entry, `.deb` script, `tarball.sh` |
| `tools/shot.ps1`, `tools/click.ps1` | GUI test helpers |
| `README.md` | user-facing usage doc: plain language for end users (what it does, screenshots, how to use); developer detail stays in `context/` |
| `assets/fonts/`, `assets/icons/` | Onest and Unbounded (OFL), SVG icons |
| `docs/screenshots/` | README screenshots (`sync`, `sync-progress`, `storage`), dark theme, default window size |
| `context/` | this knowledge base |

Details: [[architecture]].

## External dependencies

- `libadb` 0.9 (tarigo/libadb), `nusb`, `gpui` 0.3 + `gpui_platform` (separate crate in 0.3), tokio (current-thread runtime per engine thread).
- Remote: `origin https://github.com/Sander972/rust-droid-pull.git`, branch `main`. The user pushes manually.

## Canonical docs

- [[current-state]], [[architecture]], [[constraints]], [[known-issues]], [[glossary]]
- Guides: [[dev-workflow]], [[testing]], [[deployment]]
- Decisions: `context/decisions/`
- Related repo `android-copy` (Python): see the last section of `archive/HANDOFF-2026-12-12.md`.
