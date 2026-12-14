---
type: decision
status: active
area: storage
tags:
  - context
  - adr
---

# ADR-005: Storage scan = quick `du` then exact walk; sunburst chart

## Status

Accepted (picked by the user, 2026-12-13).

## Context

Show what fills `/sdcard`, fast, but accurately enough to delete from.

## Decision

- Scan with both: `du -k -d 3 /sdcard/` first so something shows within seconds, then a full `adb::list_dir` walk replaces it.
- Chart: multi-ring sunburst, modelled on SquirrelDisk.

## Consequences

- Quick tree has folders only (no files, no mtimes): delete list is enabled only after the exact walk ([[delete-list]]).
- `du` parsing must handle odd names: split on the first tab only.

## Alternatives considered

- `du` only: fast, but text parsing is fragile with odd names and has no files.
- Walk only: exact, one request per folder, slow to show anything.
- One-level pie instead of sunburst.

## Related files

- `src/storage.rs`, [[storage-chart]], `archive/superpowers/2026-12-13-storage-chart-design.md`
