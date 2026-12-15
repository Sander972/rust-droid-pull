---
type: plan
status: active
area: platform
tags:
  - context
  - plan
---

# Linux support Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Ship RustDroidPull on Linux with the same features as on Windows, an in-app fix for blocked USB access, and a `.deb` and `.tar.gz` on each release.

**Architecture:** Platform differences live in two small library modules (`paths`, `udev`) with pure, testable functions, plus `cfg!(target_os = "linux")` branches in `main.rs`. `adb.rs` opens the USB interface itself on Linux. Packages are built by `cargo-deb` and one shell script.

**Tech Stack:** Rust 2024, GPUI 0.3, libadb 0.9, nusb 0.1, cargo-deb, GitHub Actions.

**Spec:** `context/designs/2026-12-15-linux-support.md`

## Global Constraints

- No change to how the Windows app looks or behaves.
- The app never runs `sudo` and never asks for a password.
- The only phone write stays the Storage delete list. Testing delete needs the user's OK first.
- No new runtime dependencies in `Cargo.toml`. `cargo-deb` is a build tool only.
- Package names: `RustDroidPull-<ver>-linux-x86_64.tar.gz`, `rustdroidpull_<ver>_amd64.deb`. Built on Ubuntu 22.04 (glibc 2.35).
- Prose, comments and commit messages are never hard-wrapped. No AI attribution in commits. Commit locally, never push, never amend.
- Leave the user's uncommitted `installer/RustDroidPull.iss` and the 0.2.0 lines in `context/guides/deployment.md` out of these commits.
- Linux builds and tests run in WSL on a copy in `~/rust-droid-pull` (`rsync -a --delete --exclude target --exclude .git`).

## Review Focus

1. `XDG_CONFIG_HOME` set but empty or relative: ignored, `~/.config` is used (Task 1).
2. The blocked-access panel while the 2-second watcher retries: no flicker to "Connecting…" (Task 3).
3. The copied command: one line, contains the packaged rule exactly (Task 3).
4. Access blocked while the Storage page is open: the badge says so, and clicking it opens the Sync page with the panel (Task 3).
5. No usable display or graphics driver: the app prints the reason and exits instead of staying open with no window (Task 2).

## Files

| File | Responsibility |
|---|---|
| `src/paths.rs` (new) | Settings folder and path display per platform |
| `src/udev.rs` (new) | The rule, the command and the undo command |
| `src/icons.rs` (new), `assets/icons/*.svg` (new) | Embedded SVG icons for Linux |
| `src/adb.rs` | Key file permissions, `NoPermission`, clearing halted endpoints |
| `src/main.rs` | Linux title bar, resize edges, panel, icons |
| `packaging/linux/` (new) | Rule file, `.desktop`, `postinst`, `README.txt`, `tarball.sh` |
| `.github/workflows/release.yml` | Linux job feeding the release job |

---

### Task 1: Files and paths

**Files:** Create `src/paths.rs`; modify `src/lib.rs`, `src/sync.rs` (`load_excludes`), `src/main.rs` (`settings_file`, `example`), `src/adb.rs` (`host_key`).

**Interfaces (produces):**
- `paths::xdg_config(xdg: Option<OsString>, home: Option<OsString>) -> Option<PathBuf>`: the config root, pure.
- `paths::config_dir() -> Option<PathBuf>`: `<root>/RustDroidPull`. On Windows the same folder as today (`APPDATA`, else `HOME`).
- `paths::show(rel: &str) -> String`: `rel` with `/` replaced by `std::path::MAIN_SEPARATOR`.

- [ ] **Step 1: Tests in `src/paths.rs`**

```rust
#[test]
fn xdg_config_falls_back_to_home() {
    let home = || Some("/home/a".into());
    assert_eq!(xdg_config(None, home()), Some("/home/a/.config".into()));
    assert_eq!(xdg_config(Some("".into()), home()), Some("/home/a/.config".into()));
    assert_eq!(xdg_config(Some("rel/dir".into()), home()), Some("/home/a/.config".into()));
    assert_eq!(xdg_config(None, None), None);
    #[cfg(unix)]
    assert_eq!(xdg_config(Some("/cfg".into()), home()), Some("/cfg".into()));
}

#[test]
fn show_uses_the_system_separator() {
    assert_eq!(show("DCIM/Camera"), if cfg!(windows) { "DCIM\\Camera" } else { "DCIM/Camera" });
}
```

- [ ] **Step 2:** `cargo test paths` fails to compile; implement; it passes.
- [ ] **Step 3:** Use `config_dir` in `settings_file` and `show` for `example`. `load_excludes` tries `exclude.txt` next to the program, then on Linux `config_dir()`.
- [ ] **Step 4: Key permissions.** Extract `fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()>` in `adb.rs` (on unix `OpenOptions` with `create_new(true)` and `mode(0o600)`, so the file is never readable by others, not even briefly). Use it for `adbkey` only. Test, unix only: `private_file_is_owner_only` writes to a temp file and asserts `mode & 0o777 == 0o600`.
- [ ] **Step 5:** `cargo test` and `cargo clippy --all-targets` on Windows and in WSL. Commit `feat(linux): settings, exclude list and adb key in the right places`.

### Task 2: Window on Linux

**Files:** Modify `Cargo.toml`, `src/main.rs`; create `src/icons.rs`, `assets/icons/{minimize,maximize,restore,close,system,light,dark,folder}.svg`.

**Interfaces (produces):** `icons::Assets` (implements `gpui::AssetSource`, paths `icons/<name>.svg`); in `main.rs`, `fn icon(name: &'static str, glyph: &'static str) -> AnyElement` (SVG on Linux, the Segoe glyph on Windows); `fn resize_edge(pos: Point<Pixels>, size: Size<Pixels>, border: Pixels) -> Option<ResizeEdge>`.

- [ ] **Step 1:** In `Cargo.toml` add `[target.'cfg(target_os = "linux")'.dependencies] gpui_platform = { version = "0.3", features = ["wayland", "x11"] }`. Check with `cargo tree -e features` that Windows features are unchanged.
- [ ] **Step 2: Tests.** `resize_edge_finds_corners_before_sides` on a 100×100 window with a 6 px border: (2,2) TopLeft, (50,2) Top, (98,50) Right, (98,98) BottomRight, (50,50) None. `every_icon_is_embedded`: all eight names load.
- [ ] **Step 3:** Implement both. SVGs are simple strokes on a 16×16 view box, coloured through `text_color`.
- [ ] **Step 4:** Window options on Linux: `window_decorations: Some(WindowDecorations::Client)`, `app_id: Some("rustdroidpull".into())`. If the window cannot open on Linux, print the error to stderr and quit.
- [ ] **Step 5:** Title bar on Linux: captions get `on_click` (`minimize_window`, `zoom_window`, `remove_window`); drag areas start `start_window_move` on mouse-down and toggle `zoom_window` on double-click. Tabs, badge and theme buttons must not start a drag.
- [ ] **Step 6:** Resize: an overlay along the window edges on Linux, only with `Decorations::Client`, and only on sides that are not tiled (none when maximized); it sets the resize cursor and calls `start_window_resize(edge)`. It must not cover the caption buttons beyond the border width.
- [ ] **Step 7:** Folder icon through `icon("folder", "📁")` with the same spacing. Log font on Linux: `monospace`, checked on screen.
- [ ] **Step 8:** In WSL, run on Wayland and with `WAYLAND_DISPLAY=` (X11). Screenshot both pages, light and dark. Click each caption button, drag, double-click and resize. On Windows, compare before/after screenshots.
- [ ] **Step 9:** Tests and clippy on both systems. Commit `feat(linux): window, title bar buttons and icons`.

### Task 3: Blocked USB access

**Files:** Create `src/udev.rs`, `packaging/linux/70-rustdroidpull.rules`; modify `src/lib.rs`, `src/adb.rs`, `src/main.rs`.

**Interfaces (produces):** `udev::RULE: &str` (`include_str!` of the rule file), `udev::INSTALL: &str`, `udev::UNDO: &str`; `adb::ConnectError::NoPermission`; `Link::NoPermission`.

- [ ] **Step 1:** Rule file: one comment line, then exactly `SUBSYSTEM=="usb", ENV{ID_USB_INTERFACES}=="*:ff4201:*", TAG+="uaccess"`.
- [ ] **Step 2: Test** `command_installs_the_packaged_rule`: the non-comment line of `RULE` is inside `INSTALL`; `INSTALL` has no newline; `INSTALL` and `UNDO` both name `/etc/udev/rules.d/70-rustdroidpull.rules`.
- [ ] **Step 3:** Implement with the command from the spec, word for word.
- [ ] **Step 4:** `fn connect_error(e: UsbConnectError) -> ConnectError` in `adb.rs`: `Claim` → `InUse`; `Open` with `ErrorKind::PermissionDenied` → `NoPermission` on Linux only; the rest → `Failed`. Test all three on Linux, and that `Open` + `PermissionDenied` stays `Failed` on Windows. `Display` for `NoPermission`: "Linux is blocking access to the phone's USB device."
- [ ] **Step 5:** `badge()`: while the link is `NoPermission` and the phone is not prompting, keep "Linux is blocking USB access" during retries; a click opens the Sync page. `activity()` shows no "Connecting…" in that state either.
- [ ] **Step 6:** On the Sync page the panel replaces the folder tree, with the spec's text, the command in a monospace box, **Copy command** (`cx.write_to_clipboard(ClipboardItem::new_string(..))`, label becomes "Copied ✓") and **Check again** (`check_connection`), plus "If this message stays, unplug the phone and plug it back in."
- [ ] **Step 7:** In WSL, remove the test rule `/etc/udev/rules.d/51-android.rules` and reattach the phone. Expect the panel with no flicker over 10 s, and the copied text equal to `INSTALL`. Run the command. If WSL has no login seat, `uaccess` grants nothing: record that, check the tag with `udevadm info`, and grant access by `chmod` to see the panel clear itself.
- [ ] **Step 8:** Tests and clippy on both systems. Commit `feat(linux): explain blocked USB access and give the command that fixes it`.

### Task 4: USB connection errors

**Files:** Modify `src/adb.rs`.

- [ ] **Step 1:** Baseline in WSL: 30 `probe` runs, 3 s apart, waiting for the phone after each drop. Record failures by error text.
- [ ] **Step 2:** On Linux, replace `connect_by_selector` with `fn open_usb(serial: &str) -> Result<UsbTransport, UsbConnectError>`: find the device by serial and ADB interface, open, claim, `clear_halt` on both bulk endpoints, `UsbTransport::new`. Windows keeps `connect_by_selector`.
- [ ] **Step 3:** The same 30 runs again. Clearly fewer failures: keep it and commit `fix(linux): clear halted USB endpoints when connecting`. Otherwise revert, write the numbers in `context/known-issues.md`, and tell the user.

### Task 5: Packages

**Files:** Modify `Cargo.toml` (`[package.metadata.deb]`); create `packaging/linux/{rustdroidpull.desktop,postinst,README.txt,tarball.sh}`.

- [ ] **Step 1:** `.deb` metadata: name `rustdroidpull`, `depends = "$auto, libvulkan1"`, `recommends = "xdg-desktop-portal, mesa-vulkan-drivers"`. Assets: program in `usr/bin/`, rule in `usr/lib/udev/rules.d/`, `.desktop` in `usr/share/applications/`, icon in `usr/share/icons/hicolor/512x512/apps/rustdroidpull.png`. `postinst` reloads and triggers udev, and never fails the install when udev is not running. `.desktop`: `StartupWMClass=rustdroidpull`, category `Utility`.
- [ ] **Step 2:** `tarball.sh <version>` writes `target/linux/RustDroidPull-<ver>-linux-x86_64.tar.gz` with one top folder holding the program (executable), rule, icon, `LICENSE` and `README.txt`.
- [ ] **Step 3:** In WSL: build both; `dpkg-deb -I` and `-c` show the fields and files; install with `apt install ./…deb`, run `RustDroidPull`, remove it, and check nothing is left. Unpack the tarball in an empty folder and run the app from there.
- [ ] **Step 4:** Commit `build(linux): .deb and .tar.gz packages`.

### Task 6: Release workflow

**Files:** Modify `.github/workflows/release.yml`.

- [ ] **Step 1:** Add job `linux` (`ubuntu-22.04`): tag check, build libraries, tests, release build, `cargo install cargo-deb --locked`, both packages, `actions/upload-artifact@v4`. `release` gets `needs: linux` and downloads the files into `target/linux` before `gh release create`, which publishes both folders. The Windows steps and the winget regex stay as they are.
- [ ] **Step 2:** Check the YAML parses, and run the Linux job's shell steps in WSL in order. The full workflow stays unproven until the user pushes a tag.
- [ ] **Step 3:** Commit `ci(release): build Linux packages`.

### Task 7: Full check and docs

- [ ] **Step 1:** In WSL with the phone: sync from the window, the folder picker, a second sync copying 0 files, a Storage scan. Ask the user before any delete test.
- [ ] **Step 2:** README: both platforms, Linux install for each package, USB access, file locations, Linux marked "new". `CLAUDE.md`: Linux build and test commands, `paths`, `udev`, `icons`. `context/`: `constraints`, `known-issues`, `current-state`, `architecture`, `guides/{deployment,testing,dev-workflow}`, and `ADR-008-linux-window-and-usb-access.md`. State only what was tested, and list what still needs a real Linux desktop.
- [ ] **Step 3:** Final tests and clippy on both systems, screenshots saved for the user. Commit `docs: Linux support`.
