---
type: state
status: active
area: project
tags:
  - context
---

# Current state

As of 2026-12-15 (new UI built). Nothing pushed; the user pushes manually.

## Current focus

- **New UI** (frosted window, phone tree on top, control band, PC tree below, moving traces, Settings page, a PC folder per phone folder): built 2026-12-15 following `context/plans/2026-12-15-futuristic-ui.md`. See "New UI" below for what was checked and what still needs the user's hands. [[ADR-009-pc-folder-per-phone-folder]], [[settings]], [[traces]].
- Device-verify the features built while the phone was busy: [[delete-list]] (deleting, backup check in the confirmation) and Stop for sync, scan and delete.
- Sync folder tree + pre-sync estimate ([[sync]], [[ADR-007-multi-folder-sync-mirrored-layout]]): built and device-verified 2026-12-14 (see below).

## New UI (2026-12-15)

Checked on Windows 11 with the OnePlus 8 Pro, release build, throwaway folders:

- Sync of 4 folders, one with its own PC folder (807 files, 1.15 GB), Check again = up to date, only a folder whose destination changed counts as new, changing it back = up to date, Stop and Resume, Sync during an estimate.
- A destination drive that disappears (simulated with `subst`), before and during a copy: stops at once, names the folder, Retry.
- Settings file of 0.2.0: same destinations, and the same estimate as the 0.2.0 engine on the same folders (2449 files, 706,010,054 bytes).
- Blur, fonts, both themes, 940 × 660 (enforced minimum), maximized, ten ticked folders, adb in the way and **Stop adb**, refused destinations, every setting, Escape, Storage scan, Stop and the confirmation's backup check. CPU and speed numbers in [[traces]].
- Linux in WSL (X11): tests, clippy, both window frames, dragging, Close, Settings, Storage, the blocked-access panel, transparency off by default.

Still to check by hand:

- Pulling the cable during a copy (expected: packets stop within 2 s, then "Stopped" with **Retry**), and a real USB stick as destination.
- With Windows' own "Transparency effects" off: still readable? Dragging over a busy desktop: smooth? Snap Layouts and double-click with a real mouse (the hit areas are right).
- **Tap Allow on your phone**, **Could not connect**, and the chips with two phones: built, not seen.
- Linux: folder dialog and Wayland with the new UI, and a sync with it.

## Verified on a real phone

OnePlus 8 Pro, Android 16, serial `<serial>`, Windows 11 (as of 2026-12-12):

- Full [[sync]] of 300 MB + 500 small files in ~10 s at ~40 MB/s, checksums match; spaces, accents, Chinese in names; phone mtimes kept; hidden files and `.thumbnails` excluded; incremental re-run copies nothing.
- Retry: unreadable file (`chmod 000`) gets 3 attempts with reconnects, listed as failed, **Retry** copies it once readable.
- Every [[connection-badge]] state except **No phone detected**.
- Release build syncs correctly.

Sync folder tree, OnePlus 8 Pro, release build (2026-12-14), test folders under `/sdcard/rdp-*`, PC folder `C:\temp`:

- Old settings line `/sdcard/DCIM/Camera` loads as the selection `DCIM/Camera`; new settings save tab-separated, measured rate on line 3 (~20.9 MB/s weighted after a 3000-file sync).
- Tree lists `/sdcard` on connect, hidden folders hidden, lazy expand, empty folders lose their arrow; ticked / covered (dimmed) / partial (–) / off boxes distinct.
- Estimate on connect and 1 s after a tick: "Checking 5 folders…" with "–" stats, then "Ready: 707 new or changed files", 60.0 MB, ETA; hidden files excluded from the count.
- Sync of 4 folders: 707/707 copied into `<PC>\rdp-test\…` (mirrored); untick/retick then shows "Up to date".
- Expanding an unlisted folder during an estimate: listed, estimate restarted. Sync pressed during an estimate: estimate stopped, sync started (3000 files).
- Ticked folder deleted on the phone: counts as 0 files, no error, no reconnect loop; it stays in the selection ("N folders selected") with no way to untick it from the tree.
- Found and fixed: ☑ rendered as a colour emoji, so covered and ticked looked the same; checkboxes are now drawn boxes.

Custom title bar, flat UI, themes (2026-12-14, Pixel 8 Pro, debug build; see [[architecture]] UI theme and title bar):

- Native caption hidden; title bar shows icon, name, version, Sync/Storage tabs, centred status, System/Light/Dark switch, Min/Max/Close. Tabs and theme switch clicked via `click.ps1`; light/dark both render; theme saved to settings line 4 and restored on launch.
- Not yet checked by hand: window drag, Snap Layouts on Max hover, double-click to maximise, caption button hover, maximised layout, System mode following a Windows theme change, Storage chart and delete list in the light theme (the phone dropped off USB during the scan).

Linux support (2026-12-15, branch `main`, Ubuntu 22.04 in WSL2, OnePlus 8 Pro through usbipd):

- X11 (xfwm4 in Xvfb) and Wayland (WSLg): window buttons, double-click, theme switch. Dragging and resizing on X11 only.
- App installed from the `.deb`: sync of 3 files (272 MB) from the window, second sync copied nothing, Storage scan. Folder dialog with `xdg-desktop-portal-gtk`. `.deb` install and purge, `.tar.gz` run from an unpacked folder.
- USB access panel: really blocked phone, steady for 40 frames, copied command equals `udev::INSTALL`, the command ran and the phone got the `uaccess` tag.
- Sync start waits for a phone that dropped off USB ([[sync]]): 40 of 40 headless syncs in WSL succeeded, 7 only thanks to it. **Stop** during that wait: unit-tested, not clicked in the app.
- The Linux job's steps ran in WSL from the workflow file. Windows screenshots unchanged (light theme, pixel-identical).

**Linux, still needs a real PC:** whether the `uaccess` rule grants access in a normal desktop login, USB drops without usbipd ([[known-issues]]), speed with a real graphics driver, GNOME and KDE, dragging and resizing on Wayland, deleting from the Storage page. The release workflow itself has not run (needs a pushed tag).

Next for Linux:

- The user will test in a **VM** later (decided 2026-12-15), with a normal desktop login and the phone's USB device passed through. It can settle `uaccess`; it cannot fully settle the USB drops, since a VM forwards USB too.
- The Linux window and USB panel were checked again with the new UI, the folder dialog was not ([[testing]], [[ADR-008-linux-window-and-usb-access]]).
- Offered, not decided: the same wait for Storage scans.

## In progress / untested

- Unplugging the cable mid-sync (expected: stops with "Lost the phone… press Retry").
- [[delete-list]]: deleting and its Stop button, not yet run on a phone.
- [[storage-chart]]: built in `ec1a610`. TODO: device-test status not recorded in the old docs.

## Blockers

- None recorded.

## Recently decided

- Each ticked phone folder can go to its own PC folder: [[ADR-009-pc-folder-per-phone-folder]]. New look and its rules: [[constraints]].
- Custom title bar replaces the native caption and the header row.

- Sync mirrors each ticked phone folder under the PC folder by its `/sdcard`-relative path; existing PC copies from the old single-folder pair must be moved once by hand (README note).

- Multi-folder sync mirrored under one PC folder + automatic estimate: [[ADR-007-multi-folder-sync-mirrored-layout]].
- Storage scan = `du` quick pass then exact walk: [[ADR-005-storage-scan-du-then-walk]].
- Delete list with backup check against the Sync selection and PC folder: [[ADR-006-delete-list-backup-check]], [[ADR-007-multi-folder-sync-mirrored-layout]].

## Next likely tasks

- Waiting on user decision: for pre-existing PC folders whose files lack the phone mtime, treat same path + same size as copied and just stamp the phone mtime. Trade-off: a same-size real change would be missed. Not built.
- Retry only on connection errors, not device errors like "Permission denied" (currently retries pointlessly, ~6 s, harmless).
- Report unreadable folders instead of silently empty ([[known-issues]]).
- Prune sync selection items missing from their listed parent folder (a ticked folder deleted on the phone cannot be unticked today; [[known-issues]]). Offered to the user 2026-12-14, not decided.
- Optional: `tools\scroll.ps1` (WM_MOUSEWHEEL) for GUI tests ([[testing]]).
- README screenshots retaken 2026-12-15 with the new UI (recipe in [[testing]]).
- README "Why it's fast" section (2026-12-14): 100% Rust, adb protocol over USB instead of MTP, ~40 MB/s measured. User asked to claim "faster than any other program"; left out as unverified. TODO: time the same folder copy via Windows Explorer (MTP) vs the app and add the side-by-side number.
- Report the libadb key-creation bug upstream ([[known-issues]]).
- Delete list non-goals that may come back: "Copy to PC first" button in the confirmation; Gallery reindex after delete.

## Related files

- [[testing]] for device test procedures.
- `archive/HANDOFF-2026-12-12.md` for the original status snapshot.
