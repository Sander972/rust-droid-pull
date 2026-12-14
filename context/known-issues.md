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
- After a delete, the phone Gallery may still show deleted photos until Android rescans (not handled).
- A ticked sync folder deleted on the phone vanishes from the tree but stays in the selection (counts 0 files, cannot be unticked in the app). See [[sync]].

## Known causes

- Key bug: `keys::store::create_dir` walks path components and calls `mkdir("C:")`, which fails with access denied instead of "already exists".

## Workarounds

- `adb::host_key` generates and writes `adbkey` + `adbkey.pub` itself (`AdbKey::generate`, `to_pkcs8_pem`, `public_key_line`); the store only loads. Key dir: `ANDROID_USER_HOME` → `USERPROFILE` → `HOME`, like adb. **Keep until fixed upstream.**

## Behaviour notes

- `/sdcard` (FUSE) rejects Windows-invalid characters such as `?`, so invalid PC filenames are unlikely; if one occurs, `File::create` fails and the file is listed as failed.
- After "Allow" is shown, libadb waits for the user **with no timeout**: the check stays pending (yellow badge). Clicking the badge restarts the attempt and shows the prompt again.
- After a real sync ends in `Phase::Error`, and after a failed folder listing, the link resets to `Searching` so the watcher re-checks; an estimate error does not (no reconnect loop).
- adb deletes skip the phone recycle bin: no undo.
- GPUI on Windows renders `☑` (and similar ballot-box symbols) as a **colour emoji that ignores `text_color`**: two states that differ only by colour look identical. Draw such indicators as styled divs (the tree checkbox does); plain `✓` and `▸`/`▾` render as normal text.
- GPUI 0.3 scroll containers never stop wheel propagation (`paint_scroll_listener` in `div.rs` only updates its offset), so a nested `overflow_y_scroll` list and the `page` scroll together. Fix: `.on_scroll(|_, _, cx| cx.stop_propagation())` on the inner list; its own scroll still runs first (bubble iterates listeners in reverse, the scroll listener is registered after user ones). Applied to `folder-tree` only (2026-12-14); `trash-list`, `items`, `log` still chain to the page. Side effect: the page does not scroll while the pointer is over the list, even at its end. Not yet verified in the running app.

- GPUI returns the first window-control hitbox under the mouse: a `WindowControlArea::Drag` over a clickable element swallows its clicks. Put `window_control_area(..)` only on non-clickable parts of the title bar (fillers, labels, the status while it has no action).
- GPUI `with_animation` honours `App::reduce_motion`: repeating animations render at their start state with no frames. The [[activity-bar]] sweep starts off-screen, so with reduce-motion on only its text shows.

## Environment pitfalls

- Git Bash rewrites `/sdcard`-style args into Windows paths: prefix `MSYS_NO_PATHCONV=1`.
- `cargo build` fails with "access denied" on `RustDroidPull.exe` while the app runs: close it first.

## Related files / decisions

- `src/adb.rs` (`host_key`, `list_dir`), `src/sync.rs` (retry loop)
- [[ADR-001-libadb-direct-usb]], [[current-state]]
