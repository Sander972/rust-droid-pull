---
type: decision
status: active
area: sync
tags:
  - context
  - adr
---

# ADR-009: Each phone folder can have its own PC folder

## Status

Asked for by the user on 2026-12-15 during the UI redesign, built and device-verified the same day ([[sync]], [[current-state]]). Replaces the PC side of [[ADR-007-multi-folder-sync-mirrored-layout]].

## Context

ADR-007 rejected "PC folder per phone folder" (a picker per row, more settings, harder backup check). The user wants the picker next to each folder name in the PC tree, with a different destination per phone folder.

## Decision

- A ticked phone folder goes to its own PC folder if one was picked, else to the default PC folder plus its phone path, as in ADR-007.
- Files land **directly** in the picked folder: `DCIM` → `E:\Photos` gives `E:\Photos\Camera\a.jpg`, not `E:\Photos\DCIM\…`. This follows the mockup the user accepted; they did not answer the question separately.
- Two phone folders may not use the same or a nested PC folder, since equal file names would overwrite each other.
- The default PC folder moves to the Settings page.

## Consequences

- The delete list's backup check must look in each folder's own destination ([[ADR-006-delete-list-backup-check]], [[delete-list]]). Getting this wrong could let the app call an unsaved file backed up.
- Changing a destination moves nothing: the old copies stay, and the new folder gets its own.
- Settings from 0.2.0 must keep their destinations, so an update copies nothing again.

## Alternatives considered

- Keep one PC folder for everything (ADR-007): simpler, but not what the user wants.
- Land in `<picked folder>\DCIM`: closer to the mirrored layout, but the path shown would not be where the files land.

## Related files

- [[sync]], [[delete-list]], [[constraints]], `src/sync.rs`, `src/storage.rs` (`backup`), `src/tree.rs`
