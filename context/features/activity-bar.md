---
type: feature
status: active
area: ui
tags:
  - context
  - feature
---

# Activity text

## Summary

What the app is doing, in the title bar left of the gear, on the Storage and Settings pages. The Sync page shows it itself in its control band. (The 3 px bar under the title bar, 2026-12-14, was removed with the new UI.)

## Key files

- `src/main.rs`: `activity()`, `titlebar()`

## Behavior

- Priority and texts: `Deleting 3 of 10`; `Measuring the phone…`, then `Measuring folders · N done`; `Copying · 0:40 left` or the engine's message while a sync or estimate runs; `Loading folders…`; `Stopping the adb server…`; `Connecting…`; after a sync `Sync done` or `Sync done, some files failed`.
- Part of a window drag area (no click action), `Role::Status` with an aria label.

## Related

- [[connection-badge]], [[sync]], [[storage-chart]], [[delete-list]]
