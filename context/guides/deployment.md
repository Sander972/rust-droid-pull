---
type: guide
status: draft
area: release
tags:
  - context
  - guide
---

# Deployment

## Purpose

Produce and publish the app.

## Commands

```console
cargo build --release   # target/release/RustDroidPull.exe, no console window (windows_subsystem = "windows")
iscc /DAppVersion=0.2.0 installer\RustDroidPull.iss   # target\installer\RustDroidPull-0.2.0-setup.exe (Inno Setup 6: winget install JRSoftware.InnoSetup)
```

Linux (on Ubuntu 22.04):

```console
cargo install cargo-deb --version 3.8.0 --locked
cargo build --release && cargo deb --no-build -o target/linux/   # rustdroidpull_<ver>_amd64.deb, settings in Cargo.toml
sh packaging/linux/tarball.sh <ver>                              # target/linux/RustDroidPull-<ver>-linux-x86_64.tar.gz
```

## Installer

- `installer/RustDroidPull.iss` (Inno Setup): per-user install, no admin prompt, into `%LOCALAPPDATA%\Programs\RustDroidPull` (so `exclude.txt` next to the exe stays editable). Start menu shortcut, optional desktop shortcut, uninstaller in Apps. Settings in `%APPDATA%\RustDroidPull` are kept on uninstall.
- `AppId` `{CEBB2846-4EFF-4835-B08D-FAD0E953A369}` ties upgrades and uninstall together: **never change it**. Installing a newer setup over an older one upgrades in place (Restart Manager asks to close a running app).
- Silent switches (used by winget): `/VERYSILENT /SUPPRESSMSGBOXES /NORESTART`. Verified on 2026-12-14: silent install, uninstall registry entry (`HKCU\...\Uninstall\{AppId}_is1`, DisplayVersion from `/DAppVersion`), silent uninstall.
- Not code-signed: SmartScreen shows "Windows protected your PC" until the file gains reputation. winget accepts unsigned installers (they go through Microsoft's malware scan).

## Release (GitHub)

1. Bump `version` in `Cargo.toml`, commit.
2. Create tag `v<version>` and push `main` plus the tag (the user does this).
3. `.github/workflows/release.yml`: the `build` matrix (Windows and Linux in parallel) checks the tag equals `v` + Cargo version, runs the tests and builds the installer and portable exe, or the `.deb` and `.tar.gz`; then the `publish` job creates one GitHub release with all four files and generated notes. If either build fails, nothing is published.
4. To try the builds without releasing: GitHub → Actions → release → Run workflow. The files are attached to the run and nothing is published.

## winget

- Package id `Sander972.RustDroidPull`, installer type `inno`, scope `user`. Users: `winget install Sander972.RustDroidPull`; updates with `winget upgrade Sander972.RustDroidPull` (or `--all`).
- The first version is submitted by hand (the automation can only update an existing package): after the first GitHub release, run `wingetcreate new https://github.com/Sander972/rust-droid-pull/releases/download/v<ver>/RustDroidPull-<ver>-setup.exe` (`winget install Microsoft.WingetCreate`), fill in id/publisher/license/description, let it submit the PR to `microsoft/winget-pkgs`, wait for the merge.
- Then enable the `winget` job of `release.yml`: fork `microsoft/winget-pkgs` to the Sander972 account, create a classic PAT with `public_repo` scope, add it as repo secret `WINGET_TOKEN`, and set repo variable `WINGET_ENABLED=true`. Every later tag then opens the winget-pkgs update PR automatically (`vedantmgoyal9/winget-releaser`).
- The winget job lives in the same workflow because releases created with `GITHUB_TOKEN` do not trigger other workflows (an `on: release` workflow would never fire).

## Standard workflow

- Build release, run it once against a phone (release build was verified to sync correctly).
- Commits stay local; **the user reviews and pushes** to `origin https://github.com/Sander972/rust-droid-pull.git` (`main`).
- Optional runtime file: `exclude.txt` next to the exe replaces `DEFAULT_EXCLUDES`.

## Validation steps

- `cargo test`, `cargo clippy --all-targets` clean before building.

## Common pitfalls

- Close a running `RustDroidPull.exe` before building.
- Icon: `assets/icon.ico` (16-256 px) is embedded by `build.rs` (winresource) as resource ID 1, which Explorer shows on the exe and GPUI loads for the window and taskbar. `assets/icon.png` is the README logo. To change it, replace both and rebuild.
- Icon source: `Gemini_Generated_Image_ejvzioejvzioejvz.jpeg` (1024 px, white background, dark rounded square at px 135..888). Assets were made with Pillow (`python -m pip install pillow`): crop 137..887, resize, rounded-rect alpha mask radius 20.5 % (4x supersampled), save PNG 512 px and ICO 16/24/32/48/64/128/256. TODO: source file still untracked in repo root; user to decide keep/move/delete.
- TODO: no code signing.
