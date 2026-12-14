# RustDroidPull handoff

State as of 2026-12-12 (commit `a852aef` plus this document). Read this first when picking the project back up.

## What it is

A native Windows desktop app (Rust, GPUI) that copies a folder from an Android phone to a folder on the PC over USB: one-way, incremental, with progress, speed, ETA and retry. It is the Rust rewrite of the web GUI in `android-copy` (a fork of chen3feng/android-backup with a Python `webui.py`). Scope agreed with the user: **GUI sync only**; android-backup's backup CLI (per-device configs, daily multi-version snapshots with hardlinks) was deliberately not ported.

## Status

Working and tested on a real phone (OnePlus 8 Pro, Android 16, serial `<serial>`) on Windows 11:

- Full sync of 300 MB + 500 small files in about 10 s at about 40 MB/s, checksums match; spaces, accents and Chinese in names; phone mtimes kept; hidden files and `.thumbnails` excluded; incremental re-run copies nothing.
- Retry: an unreadable file (`chmod 000` in `/data/local/tmp`) gets 3 attempts with reconnects, is listed as failed, and **Retry** copies it once readable.
- Every connection badge state except **No phone detected**, which needs the cable unplugged.
- Release build (`windows_subsystem = "windows"`, no console) syncs correctly.
- `cargo test` (3 unit tests) and `cargo clippy --all-targets` are clean.

Nothing has been pushed: the remote is `origin https://github.com/Sander972/rust-droid-pull.git`, branch `main`. The user pushes manually.

## Key decisions (and why)

- **libadb 0.9 (tarigo/libadb), chosen by the user.** It speaks the ADB wire protocol directly over USB (via `nusb`), with no `adb.exe`. Consequence: it must **claim the phone's USB interface**, so it cannot work while the adb server (or Android Studio, scrcpy) holds the phone. The app detects this and offers to stop the adb server. Alternatives that were considered and rejected:
  - ImKKingshuk/Rust-ADB, the user's first pick: broken. It passes the whole command string as one argument to `adb.exe` (adb answers `unknown command devices -l`), paths are unquoted, and it has no progress. The crates.io crate named `rust-adb` is a different, unrelated project.
  - `adb_client` (cocool97): talks to the running adb server, so it would have avoided the USB conflict. Recommended, but the user chose libadb.
- **GPUI 0.3** for the UI; `gpui_platform` is a separate crate in 0.3. No component library: there is no text input anywhere. The phone folder comes from a list browser, the PC folder from the native folder dialog (`cx.prompt_for_paths`).
- **Change detection = relative path + size + mtime within 2 s** (same as android-backup and rsync), no hashing: hashing would read every phone file over USB. Copied files get the phone's mtime so they match next time.
- **Sync is one-way only**: it never writes or deletes on the phone, never deletes on the PC; overwrites a PC copy whose size/mtime differs. The only phone write in the app is the Storage page's delete list (`rm -rf` per item through the shell, after a confirmation that checks the PC copies with `needs_pull` against the Sync folder pair).

## Code map

| File | What |
|---|---|
| `src/adb.rs` | USB discovery (`list_phones`, via nusb, never claims), `adb_server_running` (probes 127.0.0.1:5037), `connect` / `connect_watched` (typed `ConnectError::{InUse, Failed}`; `WatchedKey` wraps the `AdbKey` and flags when the phone shows the "Allow USB debugging?" dialog), `host_key`, `shell`, `device_name`, `list_dir` (sync `list_v2`, follows symlinked folders via a trailing `/`, skips symlinks and special files) |
| `src/sync.rs` | Engine. `start(Job, Shared)` runs on its own thread with a tokio current-thread runtime and reports into `Arc<Mutex<Status>>`. `scan` walks folders with `list_dir`, pruning excluded folders. `needs_pull` compares. `pull_file` streams `recv_start`/`recv_next` into `<name>.rdp-part`, sets the mtime, then renames. Retries: `RETRIES = 3`, 2 s/4 s backoff, a fresh connection after every failure; if reconnecting fails the run stops with "Lost the phone…". `Status::progress/speed/eta` weight each file by `FILE_COST` (64 KiB) so folders of tiny files still move the bar. `stop` sets `Status::cancel`, checked per folder and per chunk; the run ends in `Phase::Stopped`. Unit tests at the bottom. |
| `src/storage.rs` | Storage page engine. `start(serial, SharedScan)` on its own thread: `df -k` for total/free, `du -k -d 3 /sdcard/` as a quick estimate (`parse_du`), then an exact walk with `list_dir` that replaces it. `slices`/`hit` lay out and hit-test the sunburst (angles clockwise from 12 o'clock, slices under 1° dropped). Delete list: `add_to_list`/`covered`, `backup` (which queued files are not on the PC), `delete` (own thread, one `rm -rf` per item, removes each deleted node from the scan tree with `Node::remove`). `stop`/`stop_delete` set the cancel flags. Unit tests at the bottom. |
| `src/main.rs` | GPUI window `RustDroidPull`. Two background loops: `_poll` (every 250 ms, redraws while a sync or connection check runs, and until a frame has shown the end state: `shown_running`) and `_watch` (every 2 s when idle: `list_phones` + `adb_server_running`, then `phones_seen` decides whether to `check_connection`). Connection state is `Link` plus the in-flight `check: Option<Task>` (dropping it cancels the attempt and frees the USB claim) plus the `prompted` flag; `badge()` maps that to text, colour and click action. Settings live in `%APPDATA%\RustDroidPull\settings.txt` (line 1 phone folder, line 2 PC folder). |
| `examples/probe.rs`, `examples/pull.rs` | Headless device checks: list phones and a folder; run a sync printing status. Use these to test the engine without the UI. |
| `tools/shot.ps1`, `tools/click.ps1` | GUI test helpers, see below. |

## Workarounds for upstream bugs (keep them until fixed upstream)

- **libadb 0.9 cannot create a new adb key on Windows**: `keys::store::create_dir` walks the path components and calls `mkdir("C:")`, which fails with access denied rather than "already exists". `adb::host_key` therefore generates and writes `adbkey` and `adbkey.pub` itself (`AdbKey::generate`, `to_pkcs8_pem`, `public_key_line`) and lets the store only load. Not yet reported upstream (tarigo/libadb); worth an issue.
- libadb's examples locate the key through `HOME`, which Windows does not set; `host_key` uses `ANDROID_USER_HOME`, then `USERPROFILE`, then `HOME`, like adb.

## Behaviour notes / gotchas

- Android's sync `LIST` returns an **empty listing, not an error**, for folders adb cannot read (for example `/data`). Files in such folders are silently skipped by a sync.
- `/sdcard` (FUSE) rejects Windows-invalid characters such as `?`, so invalid PC filenames are unlikely; if one occurs, `File::create` fails and the file is listed as failed.
- After the user's "Allow" prompt, libadb waits for the user **with no timeout**; the check stays pending, which is what the yellow badge shows. Clicking the badge restarts the attempt, which shows the prompt again.
- After a sync ends in `Phase::Error` (and after a failed browse) the link is reset to `Searching` so the watcher re-checks the phone.
- In Git Bash, arguments such as `/sdcard` are rewritten into Windows paths: use `MSYS_NO_PATHCONV=1` when running the examples or `adb shell`.
- `cargo build` fails with "access denied" on `RustDroidPull.exe` while the app is running: close it first.

## How to test

Unit tests: `cargo test`. Device tests need the phone connected, USB debugging authorized, and **no adb server** (`adb kill-server`):

```console
set MSYS_NO_PATHCONV=1
cargo run --example probe -- /sdcard
cargo run --example pull -- /sdcard/some-folder C:\temp\out
```

Test data used so far (create it with adb, then `adb kill-server` before running the app):

```console
adb shell 'T=/sdcard/rdp-test; mkdir -p "$T/sub dir/deep" "$T/città è" "$T/.hidden" "$T/中文目录" "$T/.thumbnails"; echo hello > "$T/top.txt"; head -c 300000000 /dev/urandom > "$T/big.bin"; for i in $(seq 1 500); do echo $i > "$T/sub dir/small_$i.txt"; done'
adb shell 'T=/data/local/tmp/rdp-fail; mkdir -p $T; echo ok > $T/a.txt; echo secret > $T/b-locked.txt; chmod 000 $T/b-locked.txt'
```

Delete both folders from the phone afterwards.

GUI testing without touching the real mouse:

- `powershell -File tools\shot.ps1 -Out C:\temp\s.png` screenshots the app window even if it is covered.
- `powershell -File tools\click.ps1 -X <x> -Y <y>` clicks at window coordinates taken from that screenshot (title bar included; at 100 % scaling the title row's badge is near y=72).
- **Do not use `SetCursorPos`/`mouse_event` synthetic input**: GPUI did not receive it, and when the app window was covered the clicks landed in another of the user's apps. Posting window messages (what `click.ps1` does) is safe and works.
- The folder picker (`Choose…`) is a native dialog that the click script cannot drive; for tests, write the PC folder into `%APPDATA%\RustDroidPull\settings.txt` before starting the app, and delete that file afterwards.
- To see the yellow "Tap Allow" badge, start the app with `ANDROID_USER_HOME` pointing at an empty temporary folder: a new key is generated and the phone shows its prompt. Have the user tap **Cancel**, then delete that folder.

## Not done / ideas for next steps

- Unplugging the cable mid-sync is untested (the code should stop with "Lost the phone… press Retry"); **No phone detected** is untested.
- Not yet tried on a phone (written while the phone was busy): the delete list and deleting, the confirmation's backup check, the Stop buttons for sync, scan and delete.
- Optional rule suggested to the user for pre-existing PC folders whose files lack the phone's mtime: treat same path and same size as already copied and just stamp the phone's mtime instead of downloading again. Trade-off: a real change that keeps the size would be missed. Not built; waiting for the user's decision.
- Possible: retry only on connection errors, not on device errors like "Permission denied", which currently retries pointlessly (harmless, about 6 s).
- Possible: multiple folder pairs per run, a cancel button, unreadable folders reported instead of silently empty, an app icon.
- The badge shows the phone label with its serial, duplicated in the phone chip; could show just the name.
- Report the libadb key-creation bug upstream.

## Related: android-copy (Python)

`android-copy` (fork of chen3feng/android-backup, branch `master`, local commits not pushed): stdlib `webui.py` + `webui.html` using `adb.exe`, plus fixes to the original project (UTF-8 decoding of adb output on Windows with Python ≤ 3.14, absolute Windows `BACKUP_DIR`, the `update_latest` return value, the device-name source on OnePlus, the Windows fallback reporting success, ffmpeg/exiftool no longer required by `backup.bat`). Note: commit `de81371` there contains both the GUI batching change and those upstream fixes, although its message only describes the former.
