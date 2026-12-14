---
type: guide
status: active
area: testing
tags:
  - context
  - guide
---

# Testing

## Purpose

Unit, device and GUI test procedures.

## Commands

```console
cargo test
set MSYS_NO_PATHCONV=1
cargo run --example probe -- /sdcard
cargo run --example pull -- /sdcard/some-folder C:\temp\out
```

## Unit tests

- `src/sync.rs`: `default_excludes_match_like_android_backup`, `needs_pull_compares_size_and_mtime`, `progress_counts_files_and_bytes`.
- `src/storage.rs`: `du_builds_tree`, `delete_list_and_tree_removal`, `backup_compares_with_the_sync_folder`, `df_parses`, `slices_and_hit`.

## Device tests

Preconditions: phone connected, USB debugging authorized, **no adb server** (`adb kill-server`).

Test data (create with adb, then `adb kill-server` before running the app; delete both folders afterwards):

```console
adb shell 'T=/sdcard/rdp-test; mkdir -p "$T/sub dir/deep" "$T/città è" "$T/.hidden" "$T/中文目录" "$T/.thumbnails"; echo hello > "$T/top.txt"; head -c 300000000 /dev/urandom > "$T/big.bin"; for i in $(seq 1 500); do echo $i > "$T/sub dir/small_$i.txt"; done'
adb shell 'T=/data/local/tmp/rdp-fail; mkdir -p $T; echo ok > $T/a.txt; echo secret > $T/b-locked.txt; chmod 000 $T/b-locked.txt'
```

- `rdp-test`: names with spaces/accents/CJK, hidden + `.thumbnails` exclusion, 300 MB throughput, 500 small files, incremental re-run.
- `rdp-fail`: retry path (unreadable file → 3 attempts → failed → **Retry** after `chmod`).

## GUI tests

- Screenshot (works even if covered): `powershell -File tools\shot.ps1 -Out C:\temp\s.png`
- Click at window coords from that screenshot (title bar included; at 100 % scaling the badge is near y=72): `powershell -File tools\click.ps1 -X <x> -Y <y>` (posts window messages).
- **Never use `SetCursorPos`/`mouse_event`**: GPUI ignores it, and with the window covered clicks landed in the user's other apps.
- Native folder dialog (`Choose…`) can't be scripted: write `%APPDATA%\RustDroidPull\settings.txt` (line 1 phone folders relative to `/sdcard`, tab-separated; line 2 PC folder; line 3 rate, may be empty) before launch; delete it afterwards.
- Icon check without eyeballing: exe icon via PowerShell `[System.Drawing.Icon]::ExtractAssociatedIcon('<exe>').ToBitmap().Save(...)`; window class icon via `GetClassLongPtr(MainWindowHandle, -14)` (GCLP_HICON, non-zero = loaded) then `[System.Drawing.Icon]::FromHandle(...)`. See [[deployment]].
- Screenshots for docs/README: the Sync page shows the phone serial and real PC paths; use placeholder folders (via `settings.txt`) before publishing one.
- Yellow "Tap Allow" badge: start the app with `ANDROID_USER_HOME` pointing to an empty temp folder (new key → phone prompts). Have the user tap **Cancel**, then delete that folder.

## Validation steps

- Untested scenarios to cover: [[current-state]].

## Common pitfalls

- See [[known-issues]] (environment pitfalls).
