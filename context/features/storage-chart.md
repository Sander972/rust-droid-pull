---
type: feature
status: active
area: storage
tags:
  - context
  - feature
---

# Storage page: sunburst of /sdcard

## Summary

SquirrelDisk-style sunburst of `/sdcard` showing what takes space, with zoom, a side panel and **Add to sync**.

## Status

Built (`d5cb4b4`, `ec1a610`). TODO: device-test result not recorded.

## Key files

- `src/storage.rs` (scan, `Node`, `parse_du`, `parse_df`, `slices`, `hit`, unit tests), `src/main.rs` (`Page::Storage`, canvas, panel)

## Behavior

- Scan ([[ADR-005-storage-scan-du-then-walk]]), own thread, one connection:
  1. `df -k /sdcard/` → total/free (`parse_df`).
  2. `du -k -d 3 /sdcard/` → quick tree, folders only (`parse_du`, split on first tab).
  3. Exact walk with `list_dir` from `/sdcard`, no exclusions (hidden folders and `.thumbnails` take real space). Replaces the quick tree, sets `exact`. Status line `Refining… N folders`.
- `Node { name, size, is_dir, files, children, … }`, children sorted by size desc; exact tree keeps file mtimes (for [[delete-list]]).
- Chart (GPUI `canvas` + `PathBuilder::arc_to` + `paint_path`): centre disc = current folder; 4 rings; angles clockwise from 12 o'clock; slices under 1° dropped. Ring-1 hue ramp purple → pink → orange → yellow → blue by size, descendants lighter. At root only: grey **Free space** arc and **System and apps** (`df` used − scanned total, if positive).
- Click folder slice → zoom; click centre or breadcrumb → up. Hit test by angle and radius (`hit`).
- Panel: name, size, `N files · M items` once exact (else `quick estimate`); **Add to sync** (adds the shown folder to the sync selection, saves settings, switches to Sync; disabled at `/sdcard` and reads **In sync selection** when already covered); scrolling list of up to 300 children (`SHOWN`), then `N more items`; root footer: System and apps, Free space.
- **Scan phone** / **Rescan**; result kept until rescan or phone change. Stop keeps the quick estimate and says sizes are estimates.
- Window 1120 × 816.

## Edge cases

- Exact tree replaces quick tree while zoomed: zoom kept by folder names, truncated where a name no longer exists.
- Rescan or phone change while zoomed: zoom resets.
- `df` missing/unparsable: chart falls back to scanned total, no free/system slices.
- Connection lost mid-walk: quick tree stays, error shows, Rescan works.

## Open questions

- None recorded.

## Related decisions

- [[ADR-005-storage-scan-du-then-walk]], [[ADR-002-gpui-no-text-inputs]]
