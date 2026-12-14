<div align="center">

<img src="assets/icon.png" alt="RustDroidPull icon" width="160">

# RustDroidPull

**Back up your Android phone's folders to your Windows PC over a USB cable, and see what fills up your phone.**

![Rust 2024](https://img.shields.io/badge/Rust-2024-b7410e?logo=rust&logoColor=white)
![Windows](https://img.shields.io/badge/Windows-native-0078d4?logo=windows&logoColor=white)
![GPUI](https://img.shields.io/badge/UI-GPUI-2b2f36)
![No adb.exe](https://img.shields.io/badge/adb.exe-not%20needed-3ddc84?logo=android&logoColor=white)
![License: MIT](https://img.shields.io/badge/license-MIT-green)

</div>

---

## What it does

RustDroidPull is a small Windows app with two pages:

- **Sync**: tick the phone folders you want (photos, downloads, WhatsApp media...), pick a folder on your PC, press **Sync to PC**. The first run copies everything; later runs copy only what is new or changed.
- **Storage**: a chart of what takes space on your phone. You can put big files or folders you no longer need on a delete list, and the app tells you which of them are not backed up on your PC yet before deleting anything.

Your phone is never changed by a sync, and nothing on your PC is ever deleted. No extra software is needed: no Android SDK, no `adb.exe`.

## Why it's fast

- **100% Rust:** one small native `.exe` with a GPU-drawn UI. No Electron, no .NET, no Java, no runtime to install.
- **No MTP:** when you plug a phone in, Windows Explorer talks to it over MTP, which is slow to open big folders, copies one file at a time and often stalls or gives up on large copies. RustDroidPull skips MTP and speaks the adb protocol straight over USB, the same channel Android developers use.
- **Quick to browse:** folders open almost instantly. For the Storage page the phone adds up folder sizes itself, so the PC doesn't have to download a listing of every file.
- **Quick to copy:** about 40 MB/s in our tests (300 MB plus 500 small files in about 10 seconds), and later syncs copy only new or changed files.

## Screenshots

**Pick the folders to back up and where they go on the PC**

![Sync page](docs/screenshots/sync.png)

**Copying, with progress, speed and time left**

![Sync in progress](docs/screenshots/sync-progress.png)

**See what fills the phone and build a delete list**

![Storage page](docs/screenshots/storage.png)

## Install

- **winget:** `winget install Sander972.RustDroidPull` (update later with `winget upgrade Sander972.RustDroidPull`).
- **Installer:** download `RustDroidPull-<version>-setup.exe` from [Releases](https://github.com/Sander972/rust-droid-pull/releases) and run it. No admin rights needed; to update, run the newer setup over the old one.
- **Portable:** download `RustDroidPull-<version>-portable.exe` from Releases and run it from anywhere.

The files are not code-signed yet, so Windows SmartScreen may say "Windows protected your PC": click **More info → Run anyway**.

## How to use it

1. On the phone, turn on **USB debugging** (Settings → Developer options) and plug it into the PC.
2. Start `RustDroidPull.exe`. The status at the top tells you what to do next:
   - **Connected · phone name**: ready to go.
   - **Tap Allow on the phone's USB debugging prompt**: accept the prompt on the phone (only the first time).
   - **adb server is using the phone · click to stop it**: another tool holds the phone; click to free it. Close Android Studio or scrcpy yourself.
3. Tick folders, press **Choose…** to pick the PC folder, then **Sync to PC**.

Each phone folder lands under the PC folder with the same path, e.g. `DCIM\Camera`. If a file fails, the app retries it, and **Retry** at the end copies whatever is still missing.

## Good to know

- **What counts as changed:** a different size, or a modification time that differs by more than 2 seconds.
- **No half-copied files:** each file is downloaded to `<name>.rdp-part` and renamed only when complete.
- **Skipped by default:** hidden files and folders (`.*`), `.thumbnails`, `.trashed-*`, `*.tmp`, `*.log`, `node_modules/`, `build/`, `logs/`. Put an `exclude.txt` (gitignore syntax) next to the exe to use your own list.
- **Phone trust:** the app reuses adb's key (`%USERPROFILE%\.android\adbkey`), so a phone that already trusts this PC for adb is not asked again.
- **Settings** (last folders, theme) are saved in `%APPDATA%\RustDroidPull\settings.txt`.
- **Upgrading from v0.1.0:** the PC folder now mirrors phone paths (`DCIM\Camera`); move existing copies there once to avoid downloading them again.

## Build from source

```console
cargo build --release      # target/release/RustDroidPull.exe
cargo test
```

Developer notes, design and decisions are in [context/](context/project-overview.md).
