---
type: guide
status: draft
area: release
tags:
  - context
  - guide
---

# Deployment

## Purpose

Produce and publish the app.

## Commands

```console
cargo build --release   # target/release/RustDroidPull.exe, no console window (windows_subsystem = "windows")
```

## Standard workflow

- Build release, run it once against a phone (release build was verified to sync correctly).
- Commits stay local; **the user reviews and pushes** to `origin https://github.com/Sander972/rust-droid-pull.git` (`main`).
- Optional runtime file: `exclude.txt` next to the exe replaces `DEFAULT_EXCLUDES`.

## Validation steps

- `cargo test`, `cargo clippy --all-targets` clean before building.

## Common pitfalls

- Close a running `RustDroidPull.exe` before building.
- Icon: `assets/icon.ico` (16-256 px) is embedded by `build.rs` (winresource) as resource ID 1, which Explorer shows on the exe and GPUI loads for the window and taskbar. `assets/icon.png` is the README logo. To change it, replace both and rebuild.
- Icon source: `Gemini_Generated_Image_ejvzioejvzioejvz.jpeg` (1024 px, white background, dark rounded square at px 135..888). Assets were made with Pillow (`python -m pip install pillow`): crop 137..887, resize, rounded-rect alpha mask radius 20.5 % (4x supersampled), save PNG 512 px and ICO 16/24/32/48/64/128/256. TODO: source file still untracked in repo root; user to decide keep/move/delete.
- TODO: no installer, packaging or signing process recorded.
