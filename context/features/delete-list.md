---
type: feature
status: active
area: storage
tags:
  - context
  - feature
---

# Delete list (Storage page)

## Summary

Queue files/folders from the [[storage-chart]], then delete them from the phone in bulk after a confirmation that reports which files are not on the PC. The app's only phone write.

## Status

Built (`5d118b0`). The confirmation's backup check was tested on a phone on 2026-12-15, also after a destination changed. **Deleting itself has not been tested on a phone yet.**

## Key files

- `src/storage.rs` (`add_to_list`, `covered`, `backup`, `delete`, `quote`, `Node::remove`, `stop_delete`, unit tests), `src/storage_page.rs` (panel buttons, delete list, confirmation), `src/main.rs` (`trash`)

## Behavior

- Enabled only after the exact scan (quick tree has no files).
- Add: `+` per side-panel row (`✓` when it or a parent is queued); **Add folder to delete list** for the shown folder (hidden at `/sdcard`).
- List holds paths relative to `/sdcard`. Adding a folder drops queued items inside it; an item inside a queued folder cannot be added.
- Queued slices drawn faded. **Delete list** card under the chart: path, size, `×` remove; total; **Clear**, **Delete all…**.
- Confirmation dialog: "Delete N items (X GB) from the phone?", with a line saying there is no recycle bin. Backup line computed on a background task ([[ADR-006-delete-list-backup-check]]):
  - a file counts as on the PC when a route covers it and `needs_pull(tree::local(routes, rel), size, mtime)` is false: only the **current** destination counts, copies in an earlier one do not;
  - all backed up → green "All N files are on the PC ✓"; else amber "N files (X) are only on the phone" + first few names.
  - Buttons **Cancel**, **Delete** (red), labelled **Delete anyway** when something is not backed up.
- Deleting: own thread, one connection, per item `rm -rf -- '<path>'` (quotes escaped) then a check that it is gone. "Deleting 3 of 10…". Success → item leaves tree (sizes/file counts updated to root, free grows) and list. Failures stay with the error.
- Path guard: empty or relative-looking path never becomes `rm -rf /sdcard` or outside it.
- Stop: checked between items; the rest stay queued. Blocks sync and scan (`running()`).

## Edge cases

- No undo: adb deletes skip the recycle bin.
- Gallery may show deleted photos until Android rescans.

## Open questions

- "Copy to PC first" button in the dialog (non-goal for now; warning points to Sync page).

## Related decisions

- [[ADR-004-one-way-sync-single-phone-write]], [[ADR-006-delete-list-backup-check]]
