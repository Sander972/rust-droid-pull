# Delete list and Stop buttons

## Why

The user wants to free space on the phone, SquirrelDisk style: collect files and folders into a delete list while browsing the Storage chart, then delete them all at once after a confirmation that says whether they are already backed up on the PC. They also want to stop any long operation (sync, storage scan, delete) instead of closing the window.

## Goals

- Add any file or folder from the Storage page to a **delete list**; review it; **Delete all…** with a confirmation.
- The confirmation tells whether every file is already on the PC, using the Sync page's folder pair.
- A **Stop** button for sync, storage scan and delete.

## Non-goals

- A "Copy to PC first" button in the dialog (the user did not ask for it; the warning points to the Sync page). Add later if wanted.
- Undo: adb deletes skip the phone's recycle bin. The dialog says so.
- Refreshing the phone's Gallery index after a delete (it may show a deleted photo until Android rescans).

## Approaches considered

- Picking: tick boxes per row vs a trash button per row vs **a delete list you add items to, then delete in bulk (picked by the user, like SquirrelDisk)**.
- Backup check: **compare with the Sync page's phone folder → PC folder pair (picked)** vs asking for a PC folder in the dialog.

## Design

### Delete list (Storage page)

- Each side-panel row gets an **add** button (`+`, becomes `✓` when the item or a parent is already in the list). The panel header gets **Add folder to delete list** for the shown folder (hidden at `/sdcard`).
- The side panel lists every item of the shown folder (scrolling), no longer only the top 14, so small files can be reached.
- The list holds paths relative to `/sdcard`. Adding a folder drops queued items inside it; an item inside a queued folder cannot be added again.
- Queued slices are drawn faded in the chart.
- A **Delete list** card under the chart: each item with its path, size and a remove `×`; total size; **Clear** and **Delete all…**.
- Adding is only possible once the exact scan has finished (the quick estimate has no files).

### Confirmation dialog

- Overlay over the page: "Delete N items (X GB) from the phone? This cannot be undone."
- Backup line, worked out on a background task when the dialog opens: for every file under the queued items (from the exact tree, which now also keeps each file's mtime), the file counts as on the PC when it lies under the Sync phone folder and `sync::needs_pull(local_path(pc_dir, rel), size, mtime)` is false.
  - All backed up: "All 1,240 files are on the PC ✓" (green).
  - Otherwise: "312 files (1.1 GB) are only on the phone" (amber), with the first few names; if no PC folder is set: "No PC folder chosen on the Sync page: nothing is checked."
- Buttons: **Cancel**, **Delete** (red), labelled **Delete anyway** when something is not backed up.

### Deleting

- Own thread, one connection, one `rm -rf -- '<path>'` per item (single quotes escaped), then a check that the path is gone. Progress line "Deleting 3 of 10…".
- After each success the item leaves the tree (sizes and file counts updated up to the root, free space grows) and the list. Failures stay in the list with the error.
- Blocks sync and scan like they block each other (`running()` covers it).

### Stop

- One cancel flag per operation (`Arc<AtomicBool>`), set by a **Stop** button that replaces the operation's start button while it runs.
- Sync: checked per chunk in `pull_file` (the `.rdp-part` file is removed) and per folder in the scan. Ends in a new `Phase::Stopped`, message "Stopped: N of M files copied"; **Retry** shows, and resumes since sync is incremental.
- Storage scan: checked per folder; keeps the quick estimate and says the sizes are estimates.
- Delete: checked between items; the rest stay in the list.

## Left to the builder

Exact copy, button placement within the rows, the overlay styling. Unit tests: shell quoting, adding/removing with parent/child overlap, removing a node updates sizes up the tree, the backup check on a temp folder.
