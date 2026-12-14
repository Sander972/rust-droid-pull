# Storage chart Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A Storage page with a SquirrelDisk-style sunburst of `/sdcard`, quick `du` pass then exact walk, and "Use as sync source".

**Architecture:** `src/storage.rs` holds the scan thread (same pattern as `sync::start`), the size tree, `du`/`df` parsing and the pure chart layout + hit test. `src/main.rs` adds the page switch, the canvas painting and the side panel.

**Tech Stack:** Rust 2024, GPUI 0.3 (`canvas`, `PathBuilder`, `paint_path`), libadb 0.9, tokio current-thread.

**Spec:** `docs/superpowers/specs/2026-12-13-storage-chart-design.md`

## Global Constraints

- No new dependencies. Never write to the phone.
- Scan and sync never run at the same time (both claim USB).
- One sentence per line in comments (no hard wrap).

## Review Focus

- Exact tree replaces the quick tree while the user is zoomed in: the zoom is kept by folder names and truncated where a name no longer exists.
- `du` output with names containing spaces, accents or CJK: split on the first tab only.
- Rescan or phone change while zoomed: zoom resets.
- `df` missing or unparsable: chart falls back to the scanned total, no free/system slices.
- Connection lost mid-walk: the quick tree stays, the error shows, Rescan works.

---

### Task 1: `storage.rs` model, parsing, layout

**Files:** Create `src/storage.rs`; modify `src/lib.rs`.

**Interfaces (produces):**
- `pub struct Node { name: String, size: u64, is_dir: bool, files: u64, children: Vec<Node> }`
- `pub fn parse_du(text: &str, root: &str) -> Node`, `pub fn parse_df(text: &str) -> Option<(u64, u64)>` (total, free bytes)
- `pub struct Slice { path: Vec<usize>, depth: usize, a0: f32, a1: f32 }`, `pub fn slices(node: &Node, full: u64, rings: usize) -> Vec<Slice>`, `pub fn hit(slices: &[Slice], depth: usize, angle: f32) -> Option<&Slice>`
- `pub struct Scan { running, tree: Option<Arc<Node>>, exact, folders, disk, error }`, `pub type SharedScan`, `pub fn start(serial: String, status: SharedScan) -> bool`

- [ ] Tests: `du_builds_tree` (nested paths, spaces and accents, root line, children sorted by size), `df_parses` (toybox header + row), `slices_and_hit` (two children 3:1 at full = total → angles 0..1.5π and 1.5π..2π; ring 2 nested inside; hit finds them; tiny child under 1° dropped).
- [ ] Implement, `cargo test` passes, commit.

### Task 2: UI page

**Files:** Modify `src/main.rs`.

- [ ] `Page { Sync, Storage }` switch in the title row; `running()` covers scan too; watcher idle while scanning; poll redraws while scanning.
- [ ] Storage page: Scan/Rescan button, breadcrumb, canvas chart (4 rings, centre disc, free + system slices at root), click hit test via stored canvas bounds, side panel (14 rows, "N more items", Use as sync source, free/system footer), status line.
- [ ] `cargo clippy --all-targets` clean, run on the phone, screenshot with `tools/shot.ps1`, commit.
