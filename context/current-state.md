---
type: state
status: active
area: project
tags:
  - context
---

# Current state

As of 2026-12-14 (sync folder tree built). Nothing pushed; the user pushes manually.

## Current focus

- Device-verify the features built while the phone was busy: [[delete-list]] (deleting, backup check in the confirmation) and Stop for sync, scan and delete.
- Sync folder tree + pre-sync estimate ([[sync]], plan `context/plans/2026-12-14-sync-folder-tree.md`): built 2026-12-14, unit-tested, clippy clean, release build OK. GUI checked with `tools\shot.ps1`: the old settings line `/sdcard/DCIM/Camera` loads as "1 folder selected" and the tree placeholder shows while the phone is not connected. **Not device-checked yet**: the adb server held the phone during the run. To do with the adb server stopped: tick 2–3 folders → "Checking…" then numbers; sync; untick/retick → "Up to date"; expand a folder during an estimate; press Sync during an estimate; tick a folder, delete it on the phone, check the estimate does not loop; check the ☑ ⊟ ☐ ▸ ▾ glyphs render.

## Verified on a real phone

OnePlus 8 Pro, Android 16, serial `<serial>`, Windows 11 (as of 2026-12-12):

- Full [[sync]] of 300 MB + 500 small files in ~10 s at ~40 MB/s, checksums match; spaces, accents, Chinese in names; phone mtimes kept; hidden files and `.thumbnails` excluded; incremental re-run copies nothing.
- Retry: unreadable file (`chmod 000`) gets 3 attempts with reconnects, listed as failed, **Retry** copies it once readable.
- Every [[connection-badge]] state except **No phone detected**.
- Release build syncs correctly.

## In progress / untested

- Unplugging the cable mid-sync (expected: stops with "Lost the phone… press Retry").
- **No phone detected** badge (needs cable unplugged).
- [[delete-list]], its backup check, Stop buttons: not yet run on a phone.
- [[storage-chart]]: built in `ec1a610`. TODO: device-test status not recorded in the old docs.

## Blockers

- None recorded.

## Recently decided

- Sync mirrors each ticked phone folder under the PC folder by its `/sdcard`-relative path; existing PC copies from the old single-folder pair must be moved once by hand (README note).

- Multi-folder sync mirrored under one PC folder + automatic estimate: [[ADR-007-multi-folder-sync-mirrored-layout]].
- Storage scan = `du` quick pass then exact walk: [[ADR-005-storage-scan-du-then-walk]].
- Delete list with backup check against the Sync folder pair: [[ADR-006-delete-list-backup-check]].

## Next likely tasks

- Waiting on user decision: for pre-existing PC folders whose files lack the phone mtime, treat same path + same size as copied and just stamp the phone mtime. Trade-off: a same-size real change would be missed. Not built.
- Retry only on connection errors, not device errors like "Permission denied" (currently retries pointlessly, ~6 s, harmless).
- Report unreadable folders instead of silently empty ([[known-issues]]).
- Badge shows phone label with serial, duplicated in the phone chip: could show just the name.
- README has no app screenshot yet: needs one with placeholder folders, not the real serial/paths ([[testing]]).
- Report the libadb key-creation bug upstream ([[known-issues]]).
- Delete list non-goals that may come back: "Copy to PC first" button in the confirmation; Gallery reindex after delete.

## Related files

- [[testing]] for device test procedures.
- `archive/HANDOFF-2026-12-12.md` for the original status snapshot.
