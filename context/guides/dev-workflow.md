---
type: guide
status: active
area: workflow
tags:
  - context
  - guide
---

# Dev workflow

## Purpose

Build, run and check the app locally.

## Commands

```console
cargo build --release                 # target/release/RustDroidPull.exe (no console: windows_subsystem in release)
cargo test                            # unit tests in src/sync.rs and src/storage.rs (no phone needed)
cargo test <name>                     # single test, e.g. cargo test du_builds_tree
cargo clippy --all-targets            # expected clean
cargo run --example probe -- /sdcard            # list phones and a phone folder
cargo run --example pull -- /sdcard/DCIM D:\x   # headless sync printing status
```

## Linux build from Windows (WSL)

```console
sudo apt install build-essential pkg-config cmake clang libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libx11-xcb-dev libxcb1-dev libfontconfig-dev libfreetype-dev mesa-vulkan-drivers
rsync -a --delete --exclude target --exclude .git /mnt/d/Programming/rust-droid-pull/ ~/rust-droid-pull/ && cd ~/rust-droid-pull
cargo test && cargo clippy --all-targets && cargo build --release
```

Phone in WSL: install `usbipd-win` on Windows, `usbipd bind --busid <id>` once as admin, then `usbipd attach --wsl --busid <id> --auto-attach` with a WSL terminal open. Windows cannot use the phone meanwhile. Close the Windows app first: it takes the phone back whenever it re-enumerates.

## Standard workflow

1. Change engine code in `src/sync.rs` / `src/storage.rs` / `src/adb.rs`; add a unit test at the bottom of the module for pure logic.
2. `cargo test`, `cargo clippy --all-targets`.
3. Device check with `examples/` before touching the UI ([[testing]]).
4. UI change in the page files, wording in `src/readout.rs` (with a test); verify with a screenshot ([[testing]]).
5. Large UI changes: first a live, clickable HTML mockup in `context/designs/`, changed until the user accepts it, then a plan in `context/plans/`, and only then code. Hand over the page itself, not screenshots of it.
6. Design-heavy features: superpowers spec/plan, then distill durable facts into `context/` (feature note, ADR) and archive the spec in `context/archive/superpowers/`.

## Two sessions in this folder

- Test a snapshot instead of the working tree, or the other session's half-done edits break the build: `git archive HEAD | tar -x -C <tmp>`, then copy your changed files over it.
- Stage files by name. For a file both sessions edited, stage only your own lines. Agree first on who edits `src/main.rs`.

## Validation steps

- `cargo test` and `cargo clippy --all-targets` clean.
- Device run for anything touching adb, sync or storage.

## Common pitfalls

- Device runs need **no adb server** (`adb kill-server`); Android Studio / scrcpy also block USB ([[ADR-001-libadb-direct-usb]]).
- Git Bash: prefix `MSYS_NO_PATHCONV=1` for `/sdcard`-style args.
- `cargo build` "access denied" on `RustDroidPull.exe`: close the running app.
