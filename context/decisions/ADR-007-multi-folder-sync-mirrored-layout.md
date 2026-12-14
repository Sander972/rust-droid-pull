---
type: decision
status: active
area: sync
tags:
  - context
  - adr
---

# ADR-007: Multi-folder sync into one PC folder mirroring /sdcard paths, with an automatic estimate

## Status

Accepted (picked by the user, 2026-12-14). Not built yet: [[2026-12-14-sync-folder-tree]] (plan in `context/plans/`).

## Context

User wants to tick several phone folders in a tree on the Sync page and see files, GB and ETA before syncing.

## Decision

- PC side: one PC folder; each ticked folder is mirrored by its path relative to `/sdcard` (`/sdcard/DCIM/Camera` → `<PC>\DCIM\Camera`).
- Estimate: automatic dry run (scan + `needs_pull`, no copy) ~1 s after the selection settles, restarted on change.

## Consequences

- Existing copies made with the old single pair (e.g. `/sdcard/DCIM` → `D:\x\Camera\…`) re-download unless the user moves them once into the mirrored layout.
- Delete list backup check changes from the folder pair to "inside a ticked folder + PC copy matches" ([[ADR-006-delete-list-backup-check]]). TODO: conflict — CLAUDE.md and [[constraints]] still say "against the Sync folder pair"; update when built.
- Removable SD card (outside `/sdcard`) cannot be picked.

## Alternatives considered

- PC folder per phone folder: picker per row, more settings, harder backup check.
- Flatten to the folder's last name: name collisions.
- Estimate via a "Check" button (goes stale silently) or on Sync with a confirm (not shown before committing).

## Related files

- [[sync]], [[delete-list]], `context/designs/2026-12-14-sync-folder-tree.md`
