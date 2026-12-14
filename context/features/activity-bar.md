---
type: feature
status: active
area: ui
tags:
  - context
  - feature
---

# Activity bar

## Summary

Shows what the app is doing at any moment: a 3 px progress bar right under the custom title bar, plus a short text at the top right of the title bar (left of the theme switch). Covers every USB operation, not just sync.

## Status

Built 2026-12-14 (uncommitted at the time of writing). Builds, clippy clean, tests pass. **Not yet seen in the running app** and not device-tested: the user's own copy of the app was running, so no second instance was launched ([[testing]]).

## Key files

- `src/main.rs`: `activity()` (text, fraction, colour), the `activity` text in the title bar's right part, the bar row between `titlebar` and `page` in `render`.

## Behavior

- `activity()` returns `Option<(String, Option<f32>, u32)>`; `None` fraction = unknown amount of work, the bar sweeps (`gpui::Animation`, 1.4 s, repeating).
- Priority and texts:
  - Delete running → `Deleting {done+1} of {total}`, fraction `done/total`, red (`bad`).
  - Storage scan → `Measuring the phone…` (quick pass), then `Measuring folders · N done`, sweep, blue (`storage`).
  - Sync copying → `Copying done / total files · Xm Ys left` (`· estimating time` before `eta()` has a value, first ~2 s), fraction `progress()`, green (`sync`).
  - Sync / estimate before copying → the engine's `message` (e.g. `Checking 5 folders…`), fallback `Connecting…`, sweep, green.
  - Folder listing → `Loading folders…`, sweep, green.
  - `stopping_adb` / connection check → `Stopping the adb server…` / `Connecting…`, sweep, muted.
- Bar row is always 3 px tall (transparent when idle) so the page does not shift.
- Text is a window drag area (no click action) and has `Role::Status` + aria label.
- The Sync section keeps its own bar and stats (speed, data, log); the top bar is the at-a-glance summary.

## Edge cases

- Only ~190 px free at the top right at the default 1120 px width (the badge is centred): long texts are truncated with "…".
- With Windows reduce-motion on, GPUI renders repeating animations at their start state: the sweep sits off-screen, so only the text shows for unknown-length work ([[known-issues]]).
- `Connecting…` duplicates the [[connection-badge]] text during a check.

## Open questions

- TODO: verify in the running app (both themes) and take screenshots.

## Related

- [[connection-badge]], [[sync]], [[storage-chart]], [[delete-list]]
