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

- `src/sync.rs`: `default_excludes_match_like_android_backup`, `needs_pull_compares_size_and_mtime`, `progress_counts_files_and_bytes`, `estimate_weights_files`, `dry_run_stop_is_silent`, `drop_estimate_clears_or_stops_only_estimates`.
- `src/tree.rs`: `tick_and_toggle`, `rows_follow_open_folders`, `parse_selection_reads_old_and_new`.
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
- Click at window coords from that screenshot (custom 40 px title bar, at 100 % scaling: tabs Sync ~x=230 / Storage ~x=302, theme switch System / Light / Dark ~x=905 / 935 / 965 at the default 1120 × 816 window, all at y≈20; the status is centred): `powershell -File tools\click.ps1 -X <x> -Y <y>` (posts window messages).
- Scroll (the folder tree holds ~9 rows, so test folders under `/sdcard/rdp-*` are off-screen): post `WM_MOUSEWHEEL` (0x020A) to the window like `click.ps1` does, but with **screen** coordinates in lParam and the delta (-120 per notch = down) in the high word of wParam; send a `WM_MOUSEMOVE` first so GPUI scrolls the element under the point. No script in `tools\` yet.
- The page scroll offset jumps when the bottom card changes height (log appears/disappears): take a fresh screenshot before every click, or clicks land on the wrong row.
- Tree/estimate test data: folders under `/sdcard/rdp-*`. Estimates are fast (400 subfolders < 2 s); to catch "Checking…" or act during an estimate, use ~3000 subfolders (~9 s): `adb shell 'T=/sdcard/rdp-slow2; for i in $(seq 1 3000); do mkdir -p $T/d$i; echo $i > $T/d$i/f.txt; done'`. Ticking a folder then `rm -rf` on the phone tests the missing-folder case. Delete all `rdp-*` folders afterwards.
- Back up `%APPDATA%\RustDroidPull\settings.txt` before a GUI/device run and point line 2 at a throwaway PC folder (a sync writes there); restore it afterwards.
- **Never use `SetCursorPos`/`mouse_event`**: GPUI ignores it, and with the window covered clicks landed in the user's other apps.
- Native folder dialog (`Choose…`) can't be scripted: write `%APPDATA%\RustDroidPull\settings.txt` (line 1 phone folders relative to `/sdcard`, tab-separated; line 2 PC folder; line 3 rate, may be empty; line 4 theme) before launch; delete it afterwards.
- Icon check without eyeballing: exe icon via PowerShell `[System.Drawing.Icon]::ExtractAssociatedIcon('<exe>').ToBitmap().Save(...)`; window class icon via `GetClassLongPtr(MainWindowHandle, -14)` (GCLP_HICON, non-zero = loaded) then `[System.Drawing.Icon]::FromHandle(...)`. See [[deployment]].
- Screenshots for docs/README (`docs/screenshots/`): write a placeholder `settings.txt` (PC folder under `C:\temp`, line 4 `dark`), take them at the default window size, restore the backed-up settings afterwards. The phone serial still shows in the badge and log, and during a sync the current phone file path shows under the stats: check both before publishing.
- Right after launch the first `click.ps1` on a tab may not register: take a fresh screenshot and click again.
- Yellow "Tap Allow" badge: start the app with `ANDROID_USER_HOME` pointing to an empty temp folder (new key → phone prompts). Have the user tap **Cancel**, then delete that folder.

## Validation steps

- Untested scenarios to cover: [[current-state]].

## Common pitfalls

- See [[known-issues]] (environment pitfalls).
