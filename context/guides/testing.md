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

- Every module of the library has its tests at the bottom, plus `src/theme.rs` (contrast) and `src/main.rs` (Linux resize edges). The wording of the Sync page is tested row by row in `src/readout.rs`.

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
- Click at window coords from that screenshot (they include an invisible 8 px window border on the left; at 100 % scaling, default 1120 × 816 window): tabs Sync 196,20 and Storage 262,20, gear 967,20, main button 115,428, phone rows from y=116 every 30 px (arrow x=43, box x=67), PC rows from y=560 every 30 px, Storage: Scan 85,150, Rescan/Stop 1058,89. `powershell -File tools\click.ps1 -X <x> -Y <y>` (posts window messages).
- Own settings without touching the user's: start the app with `APPDATA` set to a scratch folder holding `RustDroidPull\settings.txt` (on Linux `XDG_CONFIG_HOME`).
- `shot.ps1` does not capture the blur, the glass comes out as a plain tint. For the real look capture the screen, with a colourful window of your own behind the app.
- Title bar areas: send `WM_MOUSEMOVE` to a point, then `WM_NCHITTEST`: 2 = drag, 9 = Maximize (Snap Layouts), 1 = clickable.
- A drive that disappears: `subst X: <folder>` as destination, then `subst X: /D` during the copy (in Git Bash with `MSYS_NO_PATHCONV=1`).
- A pulled cable cannot be simulated: `usbipd attach` refuses a phone that a Windows program is using ("The device appears to be used by Windows"), and `--force` needs admin and swaps the driver. Ask the user.
- CPU: difference of `(Get-Process RustDroidPull).TotalProcessorTime` over ~8 s, divided by the seconds and the number of threads. Note whether the window was active: the idle drift runs only then.
- Same result as an older version: unpack both with `git archive <commit>` outside the repo, add a small example that starts a dry run from a copy of `settings.txt`, and compare files and bytes. Use a partly filled PC folder, since 0 = 0 proves nothing.
- Linux blocked-access panel in WSL: attach the phone, then as root `chmod 600` on its `/dev/bus/usb/…` node, then start the app.
- Scroll (the folder tree holds ~8 rows, so test folders under `/sdcard/rdp-*` are off-screen): post `WM_MOUSEWHEEL` (0x020A) to the window like `click.ps1` does, but with **screen** coordinates in lParam and the delta (-120 per notch = down) in the high word of wParam; send a `WM_MOUSEMOVE` first so GPUI scrolls the element under the point. No script in `tools\` yet.
- Tree/estimate test data: folders under `/sdcard/rdp-*`. Estimates are fast (400 subfolders < 2 s); to catch "Checking…" or act during an estimate, use ~3000 subfolders (~9 s): `adb shell 'T=/sdcard/rdp-slow2; for i in $(seq 1 3000); do mkdir -p $T/d$i; echo $i > $T/d$i/f.txt; done'`. Ticking a folder then `rm -rf` on the phone tests the missing-folder case. Delete all `rdp-*` folders afterwards.
- Before launching a build, check for another running `RustDroidPull.exe` (`Get-Process RustDroidPull | Select Id,Path`): the user may run their own copy from outside `target\`, possibly mid-sync. A second instance would contend for the phone over USB, so ask before launching or closing theirs.
- Back up `%APPDATA%\RustDroidPull\settings.txt` before a GUI/device run and point line 2 at a throwaway PC folder (a sync writes there); restore it afterwards.
- **Never use `SetCursorPos`/`mouse_event`**: GPUI ignores it, and with the window covered clicks landed in the user's other apps.
- The native folder dialog can't be scripted: write `settings.txt` before launch instead ([[settings]] for the format).
- Icon check without eyeballing: exe icon via PowerShell `[System.Drawing.Icon]::ExtractAssociatedIcon('<exe>').ToBitmap().Save(...)`; window class icon via `GetClassLongPtr(MainWindowHandle, -14)` (GCLP_HICON, non-zero = loaded) then `[System.Drawing.Icon]::FromHandle(...)`. See [[deployment]].
- Screenshots for docs/README (`docs/screenshots/`): write a placeholder `settings.txt` (PC folder under `C:\temp`, line 4 `dark`), take them at the default window size, restore the backed-up settings afterwards (after closing the app, which saves settings on exit). The phone serial shows only in the log (**Details**) and in the chips of two phones with the same name. The PC paths and the name of the file being copied are visible: check them before publishing.
- README demo data (~1.2 GB, ~25 s sync at 40 MB/s, so a mid-progress shot is easy at ~9 s): run with the adb server up, then `adb kill-server`. Keep it on **one line**: the same script split over several lines ran silently without creating files (cause not found). Afterwards `adb shell 'cd /sdcard && rm -rf DCIM/Camera DCIM/Screenshots Pictures/Instagram Movies/Trips Music/Albums'` (only if those folders did not exist before).

```console
adb shell 'cd /sdcard; mk() { mkdir -p "$1"; i=1; while [ $i -le $3 ]; do s=$(( $5 + RANDOM % ($6 - $5 + 1) )); f=$(printf "%s/%s_202611%02d_%02d%02d%02d.%s" "$1" "$2" $((i%28+1)) $((8+i%12)) $((i*7%60)) $((i*13%60)) "$4"); dd if=/dev/zero of="$f" bs=100k count=$s 2>/dev/null; i=$((i+1)); done; }; mk DCIM/Camera IMG 60 jpg 30 50; mk DCIM/Camera VID 5 mp4 600 1200; mk DCIM/Screenshots Screenshot 40 png 5 15; mk Pictures/Instagram IMG 20 jpg 10 20; mk Movies/Trips VID 2 mp4 1300 1700; mk Music/Albums Track 30 mp3 60 100'
```

- README shot recipe (dark theme, 1120 × 816): DCIM, Movies, Music and Pictures/Instagram ticked, DCIM with its own destination; press **Sync to PC** and shoot ~11 s later; Storage tab → Scan → DCIM → Camera → add the two biggest videos with `+` (x≈1074). The root chart is almost all free space on a near-empty phone.
- Right after launch the first `click.ps1` on a tab may not register: take a fresh screenshot and click again.
- "Tap Allow on your phone": start the app with `ANDROID_USER_HOME` pointing to an empty temp folder (new key → phone prompts). Have the user tap **Cancel**, then delete that folder.

## Linux GUI tests

- X11 in WSL: `Xvfb :77 -screen 0 1200x900x24`, `dbus-launch --exit-with-session xfwm4 --compositor=on`, then the app with `DISPLAY=:77` and `WAYLAND_DISPLAY` unset. Click with `xdotool`, take the window position from `xwininfo` (`xdotool getwindowgeometry` is off by the frame), shoot with `import -window root`. openbox has no compositor, so it tests the frame drawn by the window manager.
- Wayland in WSL (WSLg): the window belongs to `msrdc.exe`, so `shot.ps1`/`click.ps1` do not find it. Look for the exact title `RustDroidPull (Ubuntu)` with `EnumWindows`; `PrintWindow` and `PostMessage` then work. A looser match also hits browser tabs.
- Folder dialog: run the window manager and the app inside `dbus-run-session` with `XDG_CURRENT_DESKTOP=XFCE` and `xdg-desktop-portal-gtk` installed, and wait ~30 s the first time (the portal waits for PipeWire). Without the backend the app must show its message.
- USB reliability: compare two builds in **alternating** runs (old, new, old, ...), a few seconds apart, 30 pairs, with no Windows copy of the app running. A baseline taken alone gave 9 failures of 30, the alternating one 3 of 30.
- Use `XDG_CONFIG_HOME=/tmp/...` so the real settings stay untouched.
- Blocked USB: remove every rule that matches the phone, then `usbipd detach` and attach again.

## HTML mockups

- `chrome --headless --screenshot --virtual-time-budget=…` did not run `requestAnimationFrame`, so canvas and SVG animation was missing from the picture. Drive the installed Chrome with `playwright-core` instead (`chromium.launch({ executablePath: 'C:/Program Files/Google/Chrome/Application/chrome.exe' })`), from a folder outside the repo.

## Validation steps

- Untested scenarios to cover: [[current-state]].

## Common pitfalls

- See [[known-issues]] (environment pitfalls).
