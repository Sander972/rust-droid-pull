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

Accepted (picked by the user, 2026-12-14). Built and device-verified 2026-12-14 ([[sync]], [[current-state]]).

The PC side (one PC folder for everything) was replaced by [[ADR-009-pc-folder-per-phone-folder]] on 2026-12-15: it is now only the default. The estimate part stays.

## Context

User wants to tick several phone folders in a tree on the Sync page and see files, GB and ETA before syncing.

## Decision

- PC side: one PC folder; each ticked folder is mirrored by its path relative to `/sdcard` (`/sdcard/DCIM/Camera` → `<PC>\DCIM\Camera`).
- Estimate: automatic dry run (scan + `needs_pull`, no copy) ~1 s after the selection settles, restarted on change.

## Consequences

- Existing copies made with the old single pair (e.g. `/sdcard/DCIM` → `D:\x\Camera\…`) re-download unless the user moves them once into the mirrored layout.
- Delete list backup check changes from the folder pair to "inside a ticked folder + PC copy matches" ([[ADR-006-delete-list-backup-check]]).
- Removable SD card (outside `/sdcard`) cannot be picked.
- The sync rescans the phone instead of reusing the estimate's scan (a few seconds per run; cache the scanned `Remote` if that hurts).

## Alternatives considered

- PC folder per phone folder: picker per row, more settings, harder backup check.
- Flatten to the folder's last name: name collisions.
- Estimate via a "Check" button (goes stale silently) or on Sync with a confirm (not shown before committing).

## Related files

- [[sync]], [[delete-list]], `src/tree.rs`, `src/sync.rs`, `src/main.rs` (Sync page)
