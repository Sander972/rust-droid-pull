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

## Known causes

- Key bug: `keys::store::create_dir` walks path components and calls `mkdir("C:")`, which fails with access denied instead of "already exists".

## Workarounds

- `adb::host_key` generates and writes `adbkey` + `adbkey.pub` itself (`AdbKey::generate`, `to_pkcs8_pem`, `public_key_line`); the store only loads. Key dir: `ANDROID_USER_HOME` → `USERPROFILE` → `HOME`, like adb. **Keep until fixed upstream.**

## Behaviour notes

- `/sdcard` (FUSE) rejects Windows-invalid characters such as `?`, so invalid PC filenames are unlikely; if one occurs, `File::create` fails and the file is listed as failed.
- After "Allow" is shown, libadb waits for the user **with no timeout**: the check stays pending (yellow badge). Clicking the badge restarts the attempt and shows the prompt again.
- After a sync ends in `Phase::Error`, and after a failed browse, the link resets to `Searching` so the watcher re-checks.
- adb deletes skip the phone recycle bin: no undo.

## Environment pitfalls

- Git Bash rewrites `/sdcard`-style args into Windows paths: prefix `MSYS_NO_PATHCONV=1`.
- `cargo build` fails with "access denied" on `RustDroidPull.exe` while the app runs: close it first.

## Related files / decisions

- `src/adb.rs` (`host_key`, `list_dir`), `src/sync.rs` (retry loop)
- [[ADR-001-libadb-direct-usb]], [[current-state]]
