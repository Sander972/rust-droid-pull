---
type: decision
status: active
area: storage
tags:
  - context
  - adr
---

# ADR-006: Delete list with backup check against the Sync folder pair

## Status

Accepted (picked by the user, 2026-12-13).

## Context

User wants to free phone space SquirrelDisk-style, and to know before deleting whether files are already backed up.

## Decision

- Picking: a delete list you add items to while browsing, then delete in bulk.
- Backup check: compare queued files with the Sync page's phone folder → PC folder pair using `sync::needs_pull`. Amended by [[ADR-007-multi-folder-sync-mirrored-layout]]: now "inside a folder of the Sync selection + PC copy at the mirrored path matches".

## Consequences

- Files outside the Sync phone folder always count as "only on the phone".
- No PC folder set → nothing is checked; the dialog says so.

## Alternatives considered

- Tick boxes per row; trash button per row.
- Asking for a PC folder inside the dialog.

## Related files

- `src/storage.rs` (`backup`), [[delete-list]], [[ADR-003-change-detection-size-mtime]], `archive/superpowers/2026-12-13-delete-and-stop-design.md`
