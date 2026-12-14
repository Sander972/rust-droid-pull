# Storage page: what takes space on the phone

## Why

The user wants to see which folders and files fill the phone, SquirrelDisk style, and pick a big folder as the sync source. Later (not now) they want to delete items from the phone, with a confirmation first.

## Goals

- A **Storage** page next to the current sync screen (switch in the title row: `Sync | Storage`).
- A sunburst chart of `/sdcard` modelled on the user's SquirrelDisk screenshot: rings per depth, click a folder slice to zoom in, breadcrumb to go back.
- A side panel listing the current folder's biggest items with colour dot and size, and a **Use as sync source** button for the current folder.
- Results appear fast, then get exact.

## Non-goals (for now)

- Deleting from the phone. The panel leaves room for a `Delete…` button next to `Use as sync source`; it is a separate change, and the first write to the phone this app would ever do.
- Seeing app data or system files: adb cannot read them.

## Anti-goals

- The scan must never block or break a sync: both claim the phone's USB, so Scan is disabled while a sync runs and Sync is disabled while a scan runs.

## Approaches considered

- Scan: a single `du` command (fast, text parsing, fragile with odd names) vs walking folders with the existing `adb::list_dir` (exact, one request per folder, slower). **Picked by the user: both**, `du` first so something shows within seconds, then the full walk replaces it.
- Chart: multi-ring sunburst vs a one-level pie. **Picked: sunburst**, like the screenshot.

## Design

### Scan (`src/storage.rs`, new)

- `Node { name, size, is_dir, children }`, children sorted by size, biggest first.
- Runs on its own thread with a tokio current-thread runtime, like `sync::start`, reporting into `Arc<Mutex<ScanStatus>>` (`tree`, `exact: bool`, `folders_scanned`, `running`, `error`, `disk: Option<(total, free)>`).
- Phase 1, quick: `df -k /sdcard/` for total and free, then `du -k -d 3 /sdcard/` (toybox, Android 6+). Lines are `KiB<TAB>path`; build the tree from the paths. Folders only at this stage; a folder's own files show as the gap between its size and its children.
- Phase 2, exact: walk with `adb::list_dir` from `/sdcard`, depth first, updating `folders_scanned`; when finished, replace the tree and set `exact`. No exclusions: hidden folders and `.thumbnails` take real space and must show.
- One connection for the whole scan. On error keep the last tree and show the message.

### Chart (GPUI `canvas` + `PathBuilder::arc_to` + `paint_path`)

- Centre disc: size of the current folder and its name. Ring 1 = its children, rings 2–4 = deeper levels, each child's arc within its parent's angle.
- Colours: each ring-1 slice gets a hue from a purple → pink → orange → yellow → blue ramp in size order; its descendants keep the hue, lighter per ring. Thin dark gaps between slices.
- Slices under about 1° are not drawn individually; they merge into the parent's leftover.
- At the root only: a grey arc for **free space** (from `df`), and a muted **System and apps** slice = `df` used − scanned total, if positive.
- Click a folder slice → zoom into it. Click the centre or a breadcrumb segment → go up. Hit test by angle and radius from the click position.
- While phase 2 runs, a small line under the chart: `Refining… 12,400 folders`.

### Panel (right side)

- Header: current folder name, its size, `N files · M items` once exact; **Use as sync source** (sets `phone_dir`, saves settings, switches to the Sync page).
- List: up to 14 children with colour dot, name, size; clicking a folder row zooms in. Then `N more items` with their total.
- Footer at the root: Free space, System and apps.

### Page

- Title row: `RustDroidPull`, the `Sync | Storage` switch, the connection badge.
- Storage page with no scan yet: a **Scan phone** button. After a scan: the chart and panel, plus **Rescan**. The result stays until a rescan or a phone change.
- The window grows to about 1000 × 760 so chart and panel fit side by side.

## Left to the builder

Ring widths, exact colours, the slice-merge threshold, and the GUI test (screenshot with `tools/shot.ps1`). One unit test for the `du` parsing into a tree, one for the angle/radius hit test.
