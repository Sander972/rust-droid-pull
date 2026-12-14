---
type: decision
status: active
area: sync
tags:
  - context
  - adr
---

# ADR-003: Change detection by path + size + mtime

## Status

Accepted.

## Context

Incremental sync must decide which phone files to copy, cheaply, over USB.

## Decision

A file needs copying when its relative path is missing on the PC, or size differs, or mtime differs by more than 2 s (same as android-backup and rsync). No hashing. Copied files get the phone mtime so they match next time. Implemented in `sync::needs_pull`.

## Consequences

- Fast: hashing would read every phone file over USB.
- A change that keeps size and mtime is missed.
- Pre-existing PC copies without the phone mtime get re-downloaded. Proposed fix (same path + same size → just stamp mtime) awaits the user's decision ([[current-state]]).

## Alternatives considered

- Content hashing: rejected, reads every file over USB.

## Related files

- `src/sync.rs`, [[sync]], [[ADR-006-delete-list-backup-check]] (reuses `needs_pull`)
