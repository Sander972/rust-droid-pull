# CLAUDE.md

RustDroidPull: native Windows and Linux desktop app (Rust 2024, GPUI 0.3) that copies ticked phone folders into a PC folder over USB, one-way and incremental, plus a Storage page (sunburst of `/sdcard` with a delete list). Talks ADB directly over USB with `libadb` 0.9 + `nusb`, no `adb.exe`.

## Entrypoints

- `src/main.rs`: GPUI binary, all UI in one file. `src/lib.rs`: exposes `adb`, `paths`, `sync`, `storage`, `tree`, `udev` for `examples/`. Linux differences: `const LINUX` branches in `main.rs`, `paths` (settings folder), `udev` (USB access command), `packaging/linux/`.

## Commands

```console
cargo build --release                 # target/release/RustDroidPull.exe
cargo test                            # unit tests (no phone needed); cargo test <name> for one
cargo clippy --all-targets            # expected clean
cargo run --example probe -- /sdcard            # list phones and a phone folder
cargo run --example pull -- /sdcard/DCIM D:\x   # headless sync printing status
```

- Device runs need a phone with USB debugging authorized and **no adb server** (`adb kill-server`); Android Studio / scrcpy also block it.
- Linux builds and tests run in WSL on a copy of the repo: see `context/guides/dev-workflow.md`.
- Git Bash: prefix `MSYS_NO_PATHCONV=1` for `/sdcard`-style args.
- Close the running app before `cargo build` ("access denied" on the exe).

## Non-negotiable rules

- **The only phone write is the Storage delete list** (`rm -rf` per item), gated by a confirmation that checks PC copies with `needs_pull` against the Sync selection and PC folder. Sync never writes/deletes on the phone, never deletes on the PC.
- Engines (`sync::start`, `storage::start`, `storage::delete`) run on their own threads and report into `Arc<Mutex<…>>`; the UI polls, never awaits. Cancel = `Arc<AtomicBool>` in the status.
- Only one USB operation at a time (sync, scan, delete).
- Keep `adb::host_key` (libadb key-creation bug workaround) until fixed upstream.
- GUI tests: use `tools\shot.ps1` / `tools\click.ps1`; **never `SetCursorPos`/`mouse_event`**.

## Read these files for deeper context

- `context/current-state.md`: what is verified, untested, next.
- `context/architecture.md`: modules, threads, UI loops, data flow.
- `context/constraints.md`: invariants and must-not-break rules.
- `context/known-issues.md`: upstream bugs, adb quirks, pitfalls.
- `context/features/`: `sync`, `connection-badge`, `activity-bar`, `storage-chart`, `delete-list`.
- `context/decisions/`: ADR-001..008 (why libadb, no text inputs, size+mtime, one-way, du+walk, backup check, multi-folder mirrored sync, Linux window and USB access).
- `context/designs/`: feature designs (`YYYY-MM-DD-<topic>.md`); `context/plans/`: their implementation plans, same file name. New designs and plans go here, not in `docs/superpowers/`.
- `context/guides/`: `dev-workflow`, `testing` (device test data, GUI testing), `deployment`.
- `context/glossary.md`, `context/project-overview.md`. `context/archive/` is history only.
