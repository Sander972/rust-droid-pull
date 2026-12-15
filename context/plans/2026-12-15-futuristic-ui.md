---
type: plan
status: done
area: ui
tags:
  - context
  - plan
---

# Futuristic UI Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Give the real app the approved look (frosted window, phone tree on top, control band in the middle, PC tree below, moving traces, Settings page) and let each phone folder go to its own PC folder.

**Architecture:** The engine first: a sync job becomes a list of routes (phone folder → PC folder) and reports progress per folder. Everything that can be tested without a window goes into small library modules (`settings`, `readout`, `trace`). The GPUI code in `main.rs` is split by page and only draws what those modules return.

**Tech Stack:** Rust 2024, GPUI 0.3, libadb 0.9, nusb 0.1. No new crates. Two bundled fonts (OFL): Onest and Unbounded.

**Result (2026-12-15):** built. What could not be checked without the user's hands (pulling the cable, a real USB stick, Windows transparency effects off, a real mouse on the title bar) is listed in `context/current-state.md`; the three steps that include such a check stay unticked.

**Spec:** `context/designs/2026-12-14-futuristic-ui-mockup.html`. Open it in a browser: it is interactive, and it settles layout, wording, spacing and motion wherever this plan is silent.

## Before starting

This plan was written against `main.rs` as it was before the Linux work landed (`2e30833` to `82d8cfe`, all committed now). Read the current `main.rs`, `udev.rs` and [[ADR-008-linux-window-and-usb-access]] first: names and places may differ from what the tasks below say, and the blocked-access panel, `mono_font`, `own_frame` and the folder dialog message must survive. `git status` should show no changed source files, only the user's `installer/RustDroidPull.iss` and `context/guides/deployment.md`, plus this plan and its notes. Otherwise stop and ask.

## Decisions the mockup left open

| Question | Decision |
|---|---|
| Where do files land when DCIM goes to `E:\Photos`? | Directly in `E:\Photos`, as in the mockup: `/sdcard/DCIM/Camera/a.jpg` → `E:\Photos\Camera\a.jpg`. Without its own pick: `<default folder>\DCIM\Camera\a.jpg`, as today. |
| No PC folder chosen yet (new install) | The default is `<user folder>\PhoneBackup`. It is shown in every row before any sync, and created only by a sync. |
| Two phone folders, same or nested PC folder | Refused, with a message in the "This PC" header. Files with equal names would overwrite each other. |
| Rechecking when the button says "Up to date" or "Done" | The mockup's greyed-out button would leave no way to look for new photos. It becomes **Check again**. |
| What the PC tree shows when a row is opened | The folders really on the disk, read in the background. |
| Phone states missing from the mockup | Shown inside the phone panel: waiting for "Allow", adb in the way, connection error, Linux access blocked. |
| Failed files and the log | A **Details** link in the band, only after failures or an error. It opens a solid dialog with the failed files and the log. |
| Storage page | Same content and behaviour, new colours and panels. |
| Idle motion | Dots drift only while the window is active, at 20 fps. No drift in the background, so an idle app costs nothing. |
| Transparency on Linux | Off by default: most desktops do not blur, and see-through without blur is hard to read. |

Not possible in GPUI, so done differently: buttons do not scale or lift (their colour changes instead), and rows fade in instead of sliding open.

## Global Constraints

- The only phone write stays the Storage delete list. A sync never deletes on the PC. Test deleting only on a throwaway folder, after asking the user.
- The window is the only see-through surface. Panels, band, hub, settings and dialogs are fully opaque.
- No new crates. One USB operation at a time. Engines never run on the UI thread, and the UI never awaits them.
- Settings from 0.2.0 must load unchanged: lines 1 to 4 of `settings.txt` keep their meaning.
- Both Windows and Linux must build. Existing Linux title bar, resize edges and blocked-access panel keep working.
- Panel text is at least 4.5:1 against its background (disabled text excepted).
- Comments, docs and commit messages are never hard-wrapped. No AI attribution. Commit locally, never push or amend. Stage files by name, so the user's two files stay out.
- GUI tests only through `tools\shot.ps1` and `tools\click.ps1`. Before launching, check for a running `RustDroidPull.exe` and ask before closing the user's. Back up `settings.txt` and restore it afterwards.

## Review Focus

1. Two phone folders pointed at the same or a nested PC folder, also when only upper/lower case differs: refused, nothing copied (Task 1, and again in the engine in Task 2).
2. Deleting from the phone after a destination was changed: files not in the **new** destination count as "only on the phone" (Task 2).
3. The destination drive is unplugged: the sync stops at once and names the folder, instead of retrying every file for hours (Task 2).
4. Updating from 0.2.0: same destinations as before, nothing is copied again (Task 1).
5. The cable is pulled during a copy: the band says so and offers Retry, and nothing keeps moving as if data were flowing (Tasks 4 and 8).

## Files

| File | Responsibility |
|---|---|
| `src/settings.rs` (new) | Load, save and validate settings and destinations. No GPUI |
| `src/tree.rs` | Adds routes: which PC folder a phone path maps to, and clashes |
| `src/sync.rs`, `src/storage.rs` | Copy and check by route, progress per folder |
| `src/readout.rs` (new) | What the band says and does in each state, formats, current speed. No GPUI |
| `src/trace.rs` (new) | Trace geometry: lanes, rounded lines, packets. No GPUI |
| `src/main.rs` | State, USB queue, connection, window, title bar |
| `src/theme.rs` (new, binary) | Colours, fonts, shared controls (`button`, `panel`, `icon`) |
| `src/sync_page.rs`, `src/storage_page.rs`, `src/settings_page.rs` (new, binary) | One page each, as `impl RustDroidPull` blocks |
| `src/wires.rs` (new, binary) | Draws traces and hub, owns the animation clock |
| `assets/fonts/`, `assets/icons/` | Bundled fonts with licences, SVG icons |

---

### Task 1: Settings and destinations

**Files:** Create `src/settings.rs`; modify `src/tree.rs`, `src/lib.rs`, `src/main.rs` (loading, `save`).

**Interfaces (produces):**

```rust
// tree.rs
#[derive(Clone, Debug, PartialEq)]
pub struct Route { pub rel: String, pub dest: PathBuf }
/// PC path of a phone path: the covering route's dest plus the rest; the dest itself for the route's own folder.
pub fn local(routes: &[Route], rel: &str) -> Option<PathBuf>;
/// The first two routes whose dests are equal or nested, compared by path component, ignoring case on Windows.
pub fn first_clash(routes: &[Route]) -> Option<(&Route, &Route)>;

// settings.rs
pub enum Mode { System, Light, Dark }                        // moved from main.rs
pub enum Accent { Lime, Amber, Coral, Pink, Violet, Blue }   // Default: Lime
#[derive(Clone, Debug, PartialEq)]
pub struct Settings { pub selection: Vec<String>, pub root: PathBuf, pub rate: Option<f64>, pub mode: Mode, pub accent: Accent, pub glass: bool, pub motion: bool, pub dests: BTreeMap<String, PathBuf> }
impl Settings {
    pub fn parse(text: &str, defaults: Settings) -> Settings;
    pub fn to_text(&self) -> String;
    pub fn routes(&self) -> Vec<Route>;                      // one per ticked folder, sorted by rel
    /// Apply an edit, or say why not: Err names the folder and who already uses it.
    pub fn changed(&self, edit: impl FnOnce(&mut Settings)) -> Result<Settings, String>;
    /// Tick or untick. If a remembered destination now clashes it is dropped; if the default clashes too, Err.
    pub fn toggled(&self, rel: &str) -> Result<Settings, String>;
}
pub fn defaults() -> Settings;                               // root = <user folder>/PhoneBackup, glass = !Linux, motion = system_motion()
```

File format: lines 1 to 4 as today, then `key=value` lines, unknown keys ignored: `accent=lime`, `glass=on|off`, `motion=on|off`, and one `dest=<phone path><TAB><PC path>` per folder. Unticking keeps the folder's `dest`.

- [x] **Step 1: Tests**

```rust
// tree.rs
#[test]
fn local_follows_the_route() {
    let r = [Route { rel: "DCIM".into(), dest: "E:/Photos".into() }, Route { rel: "Download".into(), dest: "D:/B/Download".into() }];
    assert_eq!(local(&r, "DCIM/Camera/a.jpg"), Some(Path::new("E:/Photos").join("Camera").join("a.jpg")));
    assert_eq!(local(&r, "DCIM"), Some("E:/Photos".into()));
    assert_eq!(local(&r, "DCIMX/a.jpg"), None);
}
#[test]
fn clashes_are_equal_or_nested_folders() {
    let clash = |a: &str, b: &str| first_clash(&[Route { rel: "A".into(), dest: a.into() }, Route { rel: "B".into(), dest: b.into() }]).is_some();
    assert!(clash("E:/Photos", "E:/Photos") && clash("E:/Photos", "E:/Photos/Sub") && clash("E:/Photos/Sub", "E:/Photos"));
    assert!(!clash("E:/Photos", "E:/Photos 2"));
    assert_eq!(clash("E:/Photos", "e:/photos"), cfg!(windows));
}
// settings.rs
#[test]
fn version_0_2_0_settings_keep_their_destinations() {
    let s = Settings::parse("DCIM/Camera\tDownload\nD:\\B\n41000000\ndark\n", defaults());
    assert_eq!(s.routes(), [Route { rel: "DCIM/Camera".into(), dest: Path::new("D:\\B").join("DCIM").join("Camera") }, Route { rel: "Download".into(), dest: Path::new("D:\\B").join("Download") }]);
    assert!(s.mode == Mode::Dark && s.rate == Some(41e6) && s.accent == Accent::Lime);
    assert_eq!(Settings::parse("", defaults()), defaults(), "a first run");
}
```

Also: `settings_round_trip` (every field set, a `dest` with spaces and `città è`, one unknown key: `parse(to_text())` is equal); `a_taken_folder_is_refused` (DCIM ticked with dest `E:/Photos`; setting Movies to `E:/Photos` gives an `Err` that contains both `Photos` and `DCIM`; `root` changed so that a default would land inside `E:/Photos` is refused too); `ticking_drops_a_remembered_clash` (Movies unticked with remembered `E:/Photos`, DCIM now there: `toggled("Movies")` is `Ok` and Movies goes to the default); `a_clashing_file_loads_with_defaults` (hand-edited file with two equal dests: the clashing `dest` entries are dropped).

- [x] **Step 2:** `cargo test` fails to compile.
- [x] **Step 3: Implement.** `local` must not call `join("")`, which would add a trailing separator. `system_motion()` is true on Linux and reads the Windows "Animation effects" switch without a new crate:

```rust
#[cfg(windows)]
pub fn system_motion() -> bool {
    #[link(name = "user32")]
    unsafe extern "system" { fn SystemParametersInfoW(action: u32, param: u32, out: *mut i32, flags: u32) -> i32; }
    let mut on = 1;
    unsafe { SystemParametersInfoW(0x1042, 0, &mut on, 0) }; // SPI_GETCLIENTAREAANIMATION
    on != 0
}
```

- [x] **Step 4:** In `main.rs`, replace the fields `selection`, `pc_dir`, `rate` and `mode` with `settings: Settings`. The old UI keeps working, with `root` as its PC folder. All edits go through `changed` or `toggled`, including "Add to sync" on the Storage page.
- [x] **Step 5:** `cargo test`, `cargo clippy --all-targets` clean. Commit `feat(settings): a PC folder per phone folder, accent, transparency and motion`.

### Task 2: Copy and check by route

**Files:** Modify `src/sync.rs`, `src/storage.rs`, `src/main.rs`, `examples/pull.rs`.

**Interfaces (produces):**

```rust
pub struct Job { pub serial: String, pub routes: Vec<Route>, pub dry_run: bool }
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Folder { pub rel: String, pub files: u64, pub bytes: u64, pub done_files: u64, pub done_bytes: u64, pub exists: bool }
// Status gains:
pub folders: Vec<Folder>,        // one per route, same order, filled after the scan
pub live: Option<usize>,         // the folder being copied
pub took: Option<Duration>,      // copying time, set at Done
// storage.rs
pub fn backup(tree: &Node, items: &[String], routes: &[Route]) -> Backup;
```

- [x] **Step 1: Tests**
  - `todo_is_split_by_folder`, on a new pure function `fn plan(files: &Remote, routes: &[Route]) -> (Vec<Todo>, Vec<Folder>)` with `struct Todo { rel: String, size: u64, mtime: i64, local: PathBuf, folder: usize }`: two routes, one file already on the PC. The todo list holds only missing files, each with the right `local` and `folder`. Folder totals add up to the overall totals. `exists` is true only for the destination that is there. Todos of one folder are contiguous.
  - `missing_drive_stops_the_sync`, on `fn prepare(routes: &[Route]) -> Result<()>`, which creates every destination folder: a destination below an existing **file** (works on every system, unlike a drive letter) returns an error containing that path and "Connect the drive or pick another folder".
  - `engine_refuses_clashing_routes`: `prepare` fails for two equal destinations and creates nothing.
  - In `backup_compares_with_the_sync_folder`, pass routes and add: with DCIM's dest moved to an empty folder, all its files are missing.
- [x] **Step 2:** They fail; implement. `prepare` runs only for a real sync, before the phone is contacted. `done_bytes` of the live folder grows per chunk like the total. An estimate never creates folders. Excludes still match the path relative to `/sdcard`.
- [x] **Step 3:** "Retry carries on" in the stopped log line becomes "Resume carries on", in its test too. Delete dialog: `… are only on the phone, not in their PC folder on the Sync page:`; its "No PC folder is chosen" branch goes, since there is always one. `examples/pull.rs` sends each folder to `<pc folder>/<phone path>` as before.
- [x] **Step 4: Phone check** with `rdp-test` from `context/guides/testing.md`: `pull` copies everything, a second run copies 0 files.
- [x] **Step 5:** Tests, clippy. Commit `feat(sync): copy each phone folder to its own PC folder`.

### Task 3: Colours, fonts and the frosted window

This task proves the riskiest part first. **If the blur does not work or text on it is unreadable, stop and show the user before going on.**

**Files:** Create `src/theme.rs`, `assets/fonts/{Onest-Regular,Onest-Medium,Onest-SemiBold,Unbounded-Medium}.ttf`, `assets/fonts/OFL-{Onest,Unbounded}.txt`; modify `src/main.rs`.

**Interfaces (produces):** `theme::t() -> Theme` (as today), `theme::set(dark: bool, accent: Accent)`, `theme::load_fonts(cx: &App)`, `const UI: &str = "Onest"`, `const DISPLAY: &str = "Unbounded"`, and the shared helpers moved out of `main.rs`. New: `panel() -> Div` (opaque, 10 px radius, 1 px `line` border).

Colours are `0xRRGGBBAA` for `gpui::rgba`:

| Role | Dark | Light |
|---|---|---|
| `ink` / `ink2` | `eaf0edff` / `c1cac5ff` | `18221eff` / `333d39ff` |
| `ink3` / `ink4` (disabled) | `959e99ff` / `666e69ff` | `535e59ff` / `7a837fff` |
| `line` / `line2` / `hover` | `e9f1ec17` / `e9f1ec2e` / `e9f1ec12` | `1218151f` / `1218153d` / `12181512` |
| `glass` / `glass_off` | `101815b2` / `151e1bff` | `e7f1edcc` / `dde5e2ff` |
| `panel` / `band` | `09100dff` / `040907ff` | `f8fbfaff` / `f0f5f3ff` |
| `check` (tick on a coloured box) / `bad` | `061a14ff` / `fd736dff` | `f8fbfaff` / `c51e21ff` |
| `warn` | `f5b942ff` | `9a6700ff` |
| `traces[0..6]` | `ffb33cff` `ff6cbcff` `5cc9f9ff` `c197ffff` `ff9173ff` `76ebc5ff` | `a76100ff` `c22182ff` `0073afff` `7c44c3ff` `c0401fff` `007b66ff` |

| Accent | `accent` (fills) | `on_accent` (text on it) | `accent_text`, light theme (dark theme: same as `accent`) |
|---|---|---|---|
| Lime | `b6f259ff` | `172401ff` | `4b7100ff` |
| Amber | `ffbc36ff` | `2e1b00ff` | `885800ff` |
| Coral | `ff866eff` | `37120cff` | `9c4535ff` |
| Pink | `ff88bcff` | `341121ff` | `964267ff` |
| Violet | `c4a4feff` | `241737ff` | `6c5592ff` |
| Blue | `71bfffff` | `002139ff` | `326893ff` |

- [x] **Step 1: Test** `text_is_readable`: compute the WCAG contrast; `ink`, `ink2`, `ink3`, `bad`, `warn` and all six traces reach 4.5 on `panel`, `on_accent` on `accent`, and `accent_text` on `panel`, for both themes and all accents. If one misses, shift that colour's lightness until it passes and note it in the commit.
- [x] **Step 2: Fonts.** Google Fonts serves static files to old browsers: `curl -A "Mozilla/4.0" "https://fonts.googleapis.com/css2?family=Onest:wght@400;500;600&family=Unbounded:wght@500"` lists four `.ttf` links (about 620 KB in total, with fixed-width digits). Licences: `OFL.txt` from `github.com/simpals/onest` and `github.com/w3f/unbounded`. Embed with `include_bytes!` and `cx.text_system().add_fonts`. Root text: Onest 13 px. Unbounded Medium only for the app name, panel titles, the big number, the hub and the main button. Turn on `tnum` through `font_features` wherever a number changes.
- [x] **Step 3: Window.** `WindowBackgroundAppearance::Blurred` and root background `glass` when `settings.glass`, else `Opaque` and `glass_off`; `window.set_background_appearance` when it changes. Minimum size 940 × 660.
- [ ] **Step 4: Look at it.** Run over a bright, busy wallpaper. `shot.ps1` uses `PrintWindow`, which may not capture the blur, so ask the user to look at the real window too. Check: the blur is there, with Windows' own "Transparency effects" off it stays readable, dragging does not stutter, the three Onest weights differ, and a file name in Chinese still shows.
- [x] **Step 5:** Tests, clippy. Commit `feat(ui): frosted window, new colours and fonts`.

### Task 4: What the band says

**Files:** Create `src/readout.rs`; modify `src/lib.rs`.

**Interfaces (produces):**

```rust
pub enum Hub { NoPhone, Idle, Ready, Checking, Copying, Stopped, Done }
pub enum Action { Sync, Stop, Resume, Retry, Recheck }
pub struct View<'a> { pub connected: bool, pub ticked: usize, /** an estimate runs or is due */ pub checking: bool, /** a storage scan or delete holds the phone */ pub blocked: bool, pub status: &'a Status, pub rate: f64 }
pub struct Readout { pub hub: Hub, pub big: String, pub unit: &'static str, pub sub: String, pub action: Action, pub enabled: bool, pub details: bool }
pub fn readout(v: &View) -> Readout;
pub fn size(bytes: u64) -> String;      // "1.91 GB", "235 MB", "12 KB", "0 B"
pub fn clock(d: Duration) -> String;    // rounded up: "0:40", "12:05", "1:02:05"
/// Bytes per second over the last 2 s, so the traces follow the real speed and not the average since the start.
pub struct Speed(/* VecDeque<(Instant, u64)> */);
impl Speed { pub fn push(&mut self, now: Instant, done_bytes: u64); pub fn rate(&self) -> Option<f64>; }
```

Checked from top to bottom, first match wins. Labels: Sync = "Sync to PC", Recheck = "Check again", the others as named.

| State | hub | big / unit | sub | action |
|---|---|---|---|---|
| Real sync, before copying | Checking | Starting / … | the engine's message | Stop |
| Copying, no ETA yet | Copying | Copying / … | 4 of 303 files · 20 MB of 1.91 GB | Stop |
| Copying | Copying | 0:40 / left | 40 of 303 files · 235 MB of 1.91 GB | Stop |
| Not connected, last real sync failed | Stopped | Stopped | the engine's message | Retry, off, details |
| Not connected | NoPhone | No phone | Waiting for a USB connection | Sync, off |
| Nothing ticked | Idle | Pick folders | Nothing is ticked on the phone yet | Sync, off |
| `blocked` | Idle | Phone is busy | Waiting for the Storage page to finish | Sync, off |
| `checking` | Checking | Checking / … | 3 folders on the phone | Sync |
| Real sync: Error | Stopped | Stopped | the engine's message | Retry, details |
| Real sync: Stopped | Stopped | Stopped | 40 of 303 files copied · the rest is still on the phone | Resume |
| Done with failures | Stopped | 3 files failed | 300 of 303 files copied | Retry, details |
| Done | Done | Done | 303 files · 1.91 GB in 45 s | Recheck |
| Estimate with 0 files | Idle | Up to date | Nothing new in 3 folders | Recheck |
| Estimate | Ready | 1.91 GB | 303 new or changed files · about 56 s | Sync |
| Estimate: Error | Idle | Could not check | the engine's message | Recheck |
| Anything else (no status yet) | Checking | as `checking` | | Sync |

- [x] **Step 1: Tests.** `every_state_has_its_words`: one assertion per table row on `(hub, big, unit, sub, action, enabled, details)`. `one_file_is_singular`: "1 new or changed file", "1 file failed", "1 folder". `a_lost_phone_stops_the_show`: Phase Error, not connected: hub is `Stopped`, `enabled` is false, and the sub is the engine's "Lost the phone…" text. `speed_is_recent`: 10 s at 40 MB/s then 2 s at 5 MB/s reads 5 MB/s ± 10 %; one sample gives `None`; a smaller byte count (a new sync) starts over.
- [x] **Step 2:** They fail; implement; they pass. Commit `feat(ui): what the control band says in every state`.

### Task 5: Trace geometry

**Files:** Create `src/trace.rs`; modify `src/lib.rs`.

**Interfaces (produces):** `type P = (f32, f32);`
- `lanes(phone_y: &[f32], pc_y: &[f32], hub_x: f32) -> Vec<(f32, f32)>`: per route the x of its vertical part above and below the hub. 12 px apart, less when needed so all fit in 104 px, centred on `hub_x`.
- `wire(phone: P, pc: P, lane: (f32, f32), hub_y: f32) -> Vec<P>`: right to the lane, down into the hub, across, down, left to the PC port. 10 px corners (smaller when there is no room), 6 points each.
- `length(line: &[P]) -> f32` and `cut(line: &[P], from: f32, to: f32) -> Vec<P>`: the part between two distances, clamped.
- `packets(len: f32, offset: f32, dash: f32, gap: f32) -> Vec<(f32, f32)>`: visible pieces, clipped to the line.
- `flow(mb_per_s: f32) -> (f32, f32, f32)`: dash `4 + 0.06 s`, gap `max(10, 62 - s)`, px per second `60 + 6 s`.

- [x] **Step 1: Tests.** `lanes_never_cross`: for phone rows at y 100, 160, 190 and PC rows in another order, no two wires intersect outside the hub circle (radius 66); brute-force over segments, also with 10 routes. Rule: above the hub the topmost row takes the rightmost lane, below it the topmost takes the leftmost. `ten_lanes_fit_the_hub`. `cut_keeps_length`: `length(cut(l, 10., 60.))` is 50 ± 0.1 across a corner; out-of-range values clamp; `from >= to` is empty. `packets_move_forward`: a larger offset moves every packet toward the PC, none lies outside `0..len`. `faster_means_quicker_and_denser`: `flow(40.)` against `flow(5.)`.
- [x] **Step 2:** They fail; implement; they pass. Commit `feat(ui): trace geometry`.

### Task 6: Pages, title bar and Settings

**Files:** Create `src/storage_page.rs` (moved code only), `src/settings_page.rs`, `assets/icons/{gear,folder-open,undo,chevron,check,arrow-down}.svg`; modify `src/main.rs`, `src/theme.rs`.

- [x] **Step 1:** Move the Storage page, delete card and confirm dialog to `storage_page.rs` unchanged. Tests and clippy pass. Commit `refactor(ui): storage page in its own file`.
- [x] **Step 2: Title bar** as in the mockup: icon, name, Sync and Storage tabs with an accent underline, activity text, gear, window buttons. The theme switch, version, connection badge and the 3 px activity bar leave it. `activity()` returns `Option<String>` and shows on every page but Sync. Gear and tabs must not sit inside a `Drag` area, or Windows takes their clicks. SVG icons are used on both systems, except the Windows caption buttons, which keep their font glyphs.
- [x] **Step 3: Settings page** (`Page::Settings`): Theme, Accent color, Window transparency, Animations, Default PC folder, with the mockup's wording, plus a muted `RustDroidPull <version>` line at the bottom. Each change applies at once and is saved. The gear toggles between Settings and the page before it, and Escape leaves. Animations calls `cx.set_reduce_motion(!motion)`, also at startup. The default folder cannot be changed while the phone is in use by a sync. When `changed` refuses, the reason shows under the row in `warn`.
- [x] **Step 4:** Check in the app: every setting applies, survives a restart, and an old 4-line `settings.txt` loads. On Windows also: drag, double-click and Snap Layouts on Maximize. Remove icons nothing uses any more.
- [x] **Step 5:** Commit `feat(ui): settings page and new title bar`.

### Task 7: The Sync page

**Files:** Create `src/sync_page.rs`; modify `src/main.rs`, `src/tree.rs`.

**Interfaces:** Consumes `readout`, `Settings::{routes, changed, toggled}`, `Status.folders`. Produces `ports: Rc<RefCell<HashMap<(Side, String), Bounds<Pixels>>>>` with `enum Side { Phone, Pc }`, plus `hub_bounds`, `phone_clip` and `pc_clip` (`Rc<Cell<Bounds<Pixels>>>`), written in prepaint like `chart_bounds` today and cleared at the start of each render. Task 8 draws from them. Also produces `tree::rows_under(dir: &str, depth: usize, children, open) -> Vec<Row>`, the existing inner function of `rows` made public.

- [x] **Step 1: Test** `rows_under_one_folder`: only rows below `DCIM`, starting at the given depth.
- [x] **Step 2: Layout.** Two zones share the height around a 112 px band. Panels: 14 px from the edges, 52 % of the width, between 480 and 720 px. The hub (132 px circle) sits in the middle of the free space to their right, centred on the band, 10 px over its edges. Trees scroll inside their panel and stop wheel events, as the folder tree does now.
- [x] **Step 3: Phone panel.** Header: dot, device name without the serial, `/sdcard`; with two or more phones, one chip per phone. Rows are 30 px: chevron, box, name, count, port. A ticked folder takes the least used trace colour and keeps it until unticked; box, row tint, port and PC row share it. Colours live in `colors: BTreeMap<String, usize>` and are not saved. A collapsed parent shows the port of the ticked folder inside it. Count: `254 new · 1.48 GB`, `up to date`, `40 / 254` while copying, `✓` when done.
- [x] **Step 4: Phone states** in place of the tree: no phone, searching, connecting, "Tap Allow on your phone" with **Show the prompt again**, "Another program is using the phone" with **Stop adb**, connection error with its text and **Try again**, and the Linux panel from the Linux plan. A `fn phone_notice(&mut self, cx) -> Option<AnyElement>` returns it, since Task 9 uses it too. These reuse today's actions from `badge()`, which then goes.
- [x] **Step 5: PC panel.** One row per route, sorted like the phone tree: chevron, path with the last part in bold and a folder icon (one button, opens the system folder picker), undo arrow if it has its own folder, `from DCIM` if the names differ, then the file being copied, `+127`, or `NEW` when `exists` is false, then the port. A thin bar under the live row shows its progress. Opening a row lists its real subfolders in the background (`std::fs::read_dir`, sorted, hidden ones left out), and the list is dropped when the destination changes or a sync ends. Refusals show in the panel header in `warn` until the next change. Nothing can be picked during a sync.
- [x] **Step 6: Band and hub** from `readout`. The hub shows an arrow, a spinning arc, speed with a progress ring, percent or a tick. **Details** opens a solid dialog with the failed files and the log.
- [x] **Step 7:** Remove what is left of the old page (`field`, `stat`, `heading` if unused). Walk through every row of the Task 4 table that can be reached without the phone, then with it. Compare with the mockup in both themes at 940 × 660, 1120 × 816 and maximized.
- [x] **Step 8:** Tests, clippy. Commit `feat(ui): phone tree, control band and PC tree`.

### Task 8: Traces and motion

**Files:** Create `src/wires.rs`; modify `src/sync_page.rs`, `src/main.rs`.

**Interfaces:** Consumes `trace::*`, `ports`, `hub_bounds`, the clips, `Speed::rate`, `Status.live`. Produces `Wires`, a field of the app: `fn paint(&mut self, …)` called from a `canvas` laid over the page, under the hub and without mouse handling.

| Trace | Line | Moving part |
|---|---|---|
| Planned | 1.5 px dots every 7.5 px, 70 % | drifts 9 px/s, only while the window is active, 20 fps |
| Checking | same dots | one 26 px pulse, 380 px/s |
| Copying (live folder only) | solid, 90 % | packets from `flow`, 2.6 px, round ends, glow |
| Folder finished, or up to date | solid, 45 % | none |
| Port scrolled out of view | starts at the panel edge, 35 % | as above |

- [x] **Step 1:** Draw it. `PathBuilder` has no dash offset, so dots and packets come from `packets` + `cut`, all pieces of one colour in one path. The glow is the same packets stroked again at 7 px and 25 %, with no blur. A new trace draws itself in over 0.95 s, a removed one leaves toward the PC, lanes glide to their new place.
- [x] **Step 2: Clock.** Call `request_animation_frame` only on the Sync page while something moves; the idle drift uses a 50 ms timer. With `cx.reduce_motion()` no frames are requested, packets stand still, and traces appear at once. When a sync fails or stops, the live trace loses its packets in that same frame.
- [x] **Step 3: The other motion** with `with_animation` and `with_spring`: rows fade in when they appear (0.2 s), pages fade (0.25 s), the band text fades when its state changes but not on every tick, the switch knob slides, the tick appears, the hub pulses while copying and once when done.
- [x] **Step 4: Measure** a release build, window active, in Task Manager terms (share of the whole CPU). Idle: under 1 %, and 0 % when the window is in the background or minimized. Copying: the sync is no slower than `pull` on the same folder (within 5 %). If idle misses, drop the drift. If copying misses, cap it at 30 fps.
- [ ] **Step 5:** With the phone: traces follow scrolling, opening folders, ticking ten folders, and resizing. Pull the cable during a copy (ask the user): movement stops, the band offers Retry. Commit `feat(ui): traces show where files go and how fast`.

### Task 9: Storage page in the new look

**Files:** Modify `src/storage_page.rs`, `src/theme.rs`.

- [x] **Step 1:** Chart and list in one solid panel, the delete list in another. Main actions use the accent, deleting stays red, warnings amber; the blue role goes. The chart keeps its colours, with `panel` as its centre. `phone_notice` shows here too when the phone is not ready and nothing has been scanned.
- [x] **Step 2:** The confirm dialog is solid, with a plain dark layer behind it. Its backup check uses routes: with the phone, move DCIM to an empty folder and queue a photo. The dialog must say it is only on the phone. Cancel; delete nothing.
- [x] **Step 3:** Check both themes, scan and stop. Commit `feat(ui): storage page in the new look`.

### Task 10: Full check and docs

- [ ] **Step 1: With the phone, release build,** `settings.txt` backed up and throwaway PC folders: two folders with their own destinations and one on the default; sync; sync again copies 0 files; change one destination and only that folder counts as new; undo and it is up to date again; Stop and Resume; sync during an estimate; unplug a USB stick that is a destination (ask the user) and expect the Task 2 message.
- [x] **Step 2: Update from 0.2.0:** the user's real `settings.txt` (a copy) gives the same destinations and an estimate that matches the old version's.
- [x] **Step 3: Linux in WSL:** tests, clippy, the window, both pages, the blocked-access panel, transparency off by default.
- [x] **Step 4: Docs.** `README.md`: own folder per phone folder, Settings, font licences, new screenshots of both pages. `CLAUDE.md`: entry points. `context/`: ADR-009 (already written: set it to built), `architecture`, `constraints` (colour roles, opaque panels), `features/{sync,activity-bar,connection-badge,delete-list}`, new `features/{settings,traces}`, `known-issues`, `guides/testing` (new click positions), `current-state`. Set this plan's status to done. State only what was tested.
- [x] **Step 5:** Final tests and clippy on both systems. Save app screenshots of every page in both themes in `C:\temp\rdp-ui\` and give the user the paths. Commit `docs: new interface and destinations`.

## Not in this plan

- The Retry and unreadable-folder improvements listed in `context/current-state.md`.
- Moving files already on the PC when a destination changes: they stay where they are, and the new folder gets its own copy.
- Operating the whole app by keyboard.
- A version bump and release.
