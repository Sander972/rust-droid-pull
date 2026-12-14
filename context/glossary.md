---
type: glossary
status: active
area: project
tags:
  - context
---

# Glossary

- **Badge**: connection status in the centre of the custom title bar; `badge()` maps `Link` + `check` + `prompted` to text, colour, click action. [[connection-badge]]
- **Link**: connection state enum in `main.rs` (e.g. `Searching`).
- **Sync selection**: the phone folders ticked in the Sync page tree, relative to `/sdcard`, saved in `settings.txt` with the PC folder. Also used by the delete backup check.
- **Estimate**: a dry-run sync that stops after comparing with the PC (`Phase::Estimated`), shown in the bottom card.
- **`needs_pull`**: `sync.rs` check: does a phone file (size, mtime) need copying to its PC path. [[ADR-003-change-detection-size-mtime]]
- **`.rdp-part`**: suffix of a file being downloaded; renamed when complete.
- **`FILE_COST`**: 64 KiB per-file weight for progress/speed/ETA.
- **Quick tree / exact tree**: storage scan results from `du -k -d 3` (folders only, estimate) vs full `list_dir` walk (files + mtimes). [[ADR-005-storage-scan-du-then-walk]]
- **Delete list** (`trash` in `main.rs`): paths relative to `/sdcard` queued for deletion. [[delete-list]]
- **Sunburst**: multi-ring storage chart; ring 1 = children of the shown folder. [[storage-chart]]
- **System and apps**: `df` used − scanned total, shown at the chart root when positive.
- **`Phase::Stopped`**: sync end state after Stop.
- **adb server**: `adb.exe` daemon on `127.0.0.1:5037`; must not run while the app uses the phone.
