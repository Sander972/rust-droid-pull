---
type: decision
status: active
area: safety
tags:
  - context
  - adr
---

# ADR-004: One-way sync; the delete list is the only phone write

## Status

Accepted.

## Context

The app touches the user's phone and photo backups. Mistakes are unrecoverable (adb deletes skip the recycle bin).

## Decision

- Sync never writes or deletes on the phone and never deletes on the PC; it only overwrites a PC copy whose size/mtime differs.
- The only phone write in the whole app is the Storage page delete list: `rm -rf` per item via shell, after a confirmation that checks PC copies ([[ADR-006-delete-list-backup-check]]).

## Consequences

- Phone-side files removed after a sync stay on the PC forever.
- Any new feature that writes to the phone must be a deliberate, reviewed exception.

## Alternatives considered

- None recorded.

## Related files

- `src/sync.rs`, `src/storage.rs` (`delete`), [[constraints]], [[delete-list]]
