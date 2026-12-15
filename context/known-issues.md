---
type: issue
status: active
area: adb
tags:
  - context
---

# Known issues

## Active issues

- **libadb 0.9 cannot create a new adb key on Windows** (upstream, not yet reported to tarigo/libadb).
- libadb examples find the key via `HOME`, which Windows does not set.
- Android sync `LIST` returns an **empty listing, not an error**, for folders adb cannot read (e.g. `/data`): sync silently skips their files.
- Sync retries device errors like "Permission denied" pointlessly (3 attempts, ~6 s; harmless).
- **A full PC disk is not recognised**: the PC folder still exists, so every remaining file gets its 3 attempts (~6 s each) before it is listed as failed, unlike a missing drive, which stops the sync at once. Read in `sync::run` on 2026-12-15, not tried.
- Killing the app in the middle of a file leaves `<name>.rdp-part` on the PC (seen 2026-12-15). Harmless: the next sync of that file overwrites and renames it. A normal Stop removes it.
- After a delete, the phone Gallery may still show deleted photos until Android rescans (not handled).
- A ticked sync folder deleted on the phone vanishes from the tree but stays in the selection (counts 0 files, cannot be unticked in the app). See [[sync]].

- **Linux: the phone drops off USB on some new connections** (STALL or "hardware fault", then it re-enumerates). Seen only through WSL + usbipd so far; not yet tried on a real Linux PC. A sync or estimate started in that moment keeps trying for ~14 s (`sync::connect_patiently`): 40 of 40 syncs succeeded, 7 only thanks to it, one after 6 failed tries. Storage scans, deletes and folder listings do not retry. Measured 2026-12-15, OnePlus 8 Pro, 30 alternating pairs of `probe` runs: 3 failures as shipped, **11 with `clear_halt` on both bulk endpoints before connecting**, so that fix was removed. Do not add it back without new numbers. An earlier run of 30 gave 9 failures, but the Windows app was open at the same time and took the phone once.

## Known causes

- Key bug: `keys::store::create_dir` walks path components and calls `mkdir("C:")`, which fails with access denied instead of "already exists".

## Workarounds

- `adb::host_key` generates and writes `adbkey` + `adbkey.pub` itself (`AdbKey::generate`, `to_pkcs8_pem`, `public_key_line`); the store only loads. Key dir: `ANDROID_USER_HOME` → `USERPROFILE` → `HOME`, like adb. **Keep until fixed upstream.**

## Behaviour notes

- `/sdcard` (FUSE) rejects Windows-invalid characters such as `?`, so invalid PC filenames are unlikely; if one occurs, `File::create` fails and the file is listed as failed.
- After "Allow" is shown, libadb waits for the user **with no timeout**: the check stays pending ("Tap Allow on your phone"). **Show the prompt again** restarts the attempt.
- After a real sync ends in `Phase::Error`, and after a failed folder listing, the link resets to `Searching` so the watcher re-checks; an estimate error does not (no reconnect loop).
- adb deletes skip the phone recycle bin: no undo.
- GPUI on Windows renders `☑` (and similar ballot-box symbols) as a **colour emoji that ignores `text_color`**: two states that differ only by colour look identical. Draw such indicators as styled divs (the tree checkbox does); plain `✓` and `▸`/`▾` render as normal text.
- GPUI 0.3 scroll containers never stop wheel propagation (`paint_scroll_listener` in `div.rs` only updates its offset), so a nested `overflow_y_scroll` list and the `page` scroll together. Fix: `.on_scroll(|_, _, cx| cx.stop_propagation())` on the inner list; its own scroll still runs first (bubble iterates listeners in reverse, the scroll listener is registered after user ones). Applied to both trees of the Sync page and the Linux USB panel (`scroll()` in `sync_page.rs`); `trash-list` and `items` on the Storage page still chain to the page. Side effect: the page does not scroll while the pointer is over the list, even at its end.

- GPUI returns the first window-control hitbox under the mouse: a `WindowControlArea::Drag` over a clickable element swallows its clicks. Put `window_control_area(..)` only on non-clickable parts of the title bar (fillers, labels, the status while it has no action).
- GPUI `with_animation` honours `App::reduce_motion`: repeating animations render at their start state with no frames. One-shot animations render at their end state.
- GPUI 0.3 never reads the system's reduced-motion setting: nothing in its crates calls `set_reduce_motion` outside tests (read in the sources, 2026-12-15). The app calls it itself, from the Animations setting ([[settings]]).
- GPUI 0.3 `PathBuilder` has a `dash_array` but no dash offset (always 0): moving dashes must be cut and drawn as separate pieces each frame. Elements have no scale transform, only `svg()` can be transformed.
- GPUI 0.3 window blur on Windows: `WindowBackgroundAppearance::Blurred` sets the acrylic accent through `SetWindowCompositionAttribute`, and `window.set_background_appearance` switches it at run time. Seen working on Windows 11 on 2026-12-15, both themes. `PrintWindow` screenshots do not show it ([[testing]]).
- GPUI lays out the whole window before painting any of it, so a `canvas` may read in its paint step what other elements stored in their prepaint step (the traces do).
- GPUI answers Windows' `WM_NCHITTEST` from the last mouse position it saw.
- Rust 2024: a helper that takes `cx: &mut Context<Self>` and returns `impl IntoElement` keeps `cx` borrowed, so it cannot be called in a loop or `map` ("captured variable cannot escape"). Return `AnyElement`, or add `+ use<>`.

- GPUI 0.3 on Linux: `window_control_area` does nothing (Wayland and X11), the app moves, resizes and closes its window itself. `svg()` does not inherit the text colour. The font name `monospace` is not resolved (`mono_font` picks an installed one).
- X11 without a compositor: GPUI refuses client-side decorations, the window manager draws its own frame, and the app hides its window buttons (`own_frame`).
- Linux folder dialog: needs a desktop portal backend (`xdg-desktop-portal-gtk`, `-gnome`, `-kde`). Without one the app shows a message under the PC folder.

## Environment pitfalls

- A build in WSL creates its own adb key in `~/.android`, so the phone asks again: until **Allow** is tapped, `probe` prints the phone and then hangs with no message.
- WSL stops when idle, which closes the app and detaches the phone: keep a WSL terminal (or `wsl -- sleep 7200`) open.
- WSL has no login seat, so a `uaccess` udev rule sets the tag but grants nothing there. For tests use a rule with `MODE="0666"`.

- Git Bash rewrites `/sdcard`-style args into Windows paths: prefix `MSYS_NO_PATHCONV=1`.
- `cargo build` fails with "access denied" on `RustDroidPull.exe` while the app runs: close it first.

## Related files / decisions

- `src/adb.rs` (`host_key`, `list_dir`), `src/sync.rs` (retry loop)
- [[ADR-001-libadb-direct-usb]], [[current-state]]
