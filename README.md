<div align="center">

<img src="assets/icon.png" alt="RustDroidPull icon" width="160">

# RustDroidPull

**Back up your Android phone's folders to your Windows or Linux PC over a USB cable, and see what fills up your phone.**

![Rust 2024](https://img.shields.io/badge/Rust-2024-b7410e?logo=rust&logoColor=white)
![Windows](https://img.shields.io/badge/Windows-native-0078d4?logo=windows&logoColor=white)
![Linux](https://img.shields.io/badge/Linux-new-f5b942?logo=linux&logoColor=white)
![GPUI](https://img.shields.io/badge/UI-GPUI-2b2f36)
![No adb.exe](https://img.shields.io/badge/adb.exe-not%20needed-3ddc84?logo=android&logoColor=white)
![License: MIT](https://img.shields.io/badge/license-MIT-green)

</div>

---

## What it does

RustDroidPull is a small app for Windows and Linux with two pages:

- **Sync**: tick the phone folders you want (photos, downloads, WhatsApp media...), choose where each one goes on your PC, press **Sync to PC**. The first run copies everything; later runs copy only what is new or changed.
- **Storage**: a chart of what takes space on your phone. You can put big files or folders you no longer need on a delete list, and the app tells you which of them are not backed up on your PC yet before deleting anything.

Your phone is never changed by a sync, and nothing on your PC is ever deleted. No extra software is needed: no Android SDK, no `adb.exe`.

## Why it's fast

- **100% Rust:** one native program with a GPU-drawn UI. No Electron, no .NET, no Java, no runtime to install.
- **No MTP:** when you plug a phone in, Windows Explorer talks to it over MTP, which is slow to open big folders, copies one file at a time and often stalls or gives up on large copies. RustDroidPull skips MTP and speaks the adb protocol straight over USB, the same channel Android developers use.
- **Quick to browse:** folders open almost instantly. For the Storage page the phone adds up folder sizes itself, so the PC doesn't have to download a listing of every file.
- **Quick to copy:** about 40 MB/s in our tests (300 MB plus 500 small files in about 10 seconds), and later syncs copy only new or changed files.

## Screenshots

**Pick the folders to back up and where they go on the PC**

![Sync page](docs/screenshots/sync.png)

**Copying: the lines show which folder is being copied and how fast**

![Sync in progress](docs/screenshots/sync-progress.png)

**See what fills the phone and build a delete list**

![Storage page](docs/screenshots/storage.png)

## Install

### Windows

- **Installer:** download `RustDroidPull-<version>-setup.exe` from [Releases](https://github.com/Sander972/rust-droid-pull/releases) and run it. No admin rights needed; to update, run the newer setup over the old one.
- **Portable:** download `RustDroidPull-<version>-portable.exe` from Releases and run it from anywhere.

The files are not code-signed yet, so Windows SmartScreen may say "Windows protected your PC": click **More info → Run anyway**.

### Linux (new)

For 64-bit Intel/AMD PCs with Ubuntu 22.04, Debian 12, Fedora 36 or newer. Linux support is new and has so far been tested only on Ubuntu inside Windows (WSL), so please [report](https://github.com/Sander972/rust-droid-pull/issues) what does not work on your PC.

- **Ubuntu, Debian, Mint:** download `rustdroidpull_<version>_amd64.deb` from [Releases](https://github.com/Sander972/rust-droid-pull/releases), then `sudo apt install ./rustdroidpull_<version>_amd64.deb`. It adds RustDroidPull to the app menu and sets up USB access.
- **Other distributions:** download `RustDroidPull-<version>-linux-x86_64.tar.gz`, unpack it and run `./RustDroidPull`.

**If the app says Linux is blocking USB access:** Linux lets only the administrator talk to USB devices directly until a rule allows it. The app shows the command that adds the rule, with a copy button and an explanation; run it once in a terminal.

In our Linux tests the phone sometimes dropped off USB for a moment. A sync waits about 15 seconds for it to come back; if it still stops with "device not found" or a USB error, press **Retry**.

## How to use it

1. On the phone, turn on **USB debugging** (Settings → Developer options) and plug it into the PC.
2. Start RustDroidPull. The phone panel tells you what to do next:
   - **Tap Allow on your phone**: accept the prompt on the phone (only the first time).
   - **Another program is using the phone**: press **Stop adb** to free it. Close Android Studio or scrcpy yourself.
   - Your phone's name and its folders: ready to go.
3. Tick folders at the top. Each one gets a row under **This PC** at the bottom, showing where its files will go.
4. To send a folder somewhere else, click its path and pick a folder. What is inside the phone folder lands directly there: with `DCIM` set to `E:\Photos`, a photo ends up in `E:\Photos\Camera`. The arrow next to the path brings the default back.
5. Press **Sync to PC**.

Folders without their own pick go to the default PC folder under their phone path, e.g. `PhoneBackup\DCIM\Camera` in your user folder. You can change the default in the settings. Two phone folders cannot share a PC folder, because files with the same name would overwrite each other.

If a file fails, the app retries it, and **Retry** at the end copies whatever is still missing. **Details** lists the files and the reasons.

**Settings** (the gear at the top right): light or dark theme, accent color, window transparency, animations and the default PC folder.

## Good to know

- **What counts as changed:** a different size, or a modification time that differs by more than 2 seconds.
- **No half-copied files:** each file is downloaded to `<name>.rdp-part` and renamed only when complete.
- **Skipped by default:** hidden files and folders (`.*`), `.thumbnails`, `.trashed-*`, `*.tmp`, `*.log`, `node_modules/`, `build/`, `logs/`. Put an `exclude.txt` (gitignore syntax) next to the program, or on Linux in `~/.config/RustDroidPull`, to use your own list.
- **Phone trust:** the app reuses adb's key (`%USERPROFILE%\.android\adbkey`, on Linux `~/.android/adbkey`), so a phone that already trusts this PC for adb is not asked again.
- **Changing a destination moves nothing:** files already on the PC stay where they are, and the new folder gets its own copy.
- **Settings** (folders, destinations, look) are saved in `%APPDATA%\RustDroidPull\settings.txt`, on Linux `~/.config/RustDroidPull/settings.txt`.
- **Upgrading from v0.1.0:** the PC folder now mirrors phone paths (`DCIM\Camera`); move existing copies there once to avoid downloading them again.

## Build from source

```console
cargo build --release      # target/release/RustDroidPull.exe, on Linux target/release/RustDroidPull
cargo test
```

On Ubuntu or Debian, first install `build-essential pkg-config cmake clang libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libx11-xcb-dev libxcb1-dev libfontconfig-dev libfreetype-dev`.

Developer notes, design and decisions are in [context/](context/project-overview.md).

The bundled fonts, [Onest](https://github.com/simpals/onest) and [Unbounded](https://github.com/w3f/unbounded), are under the SIL Open Font License (texts in [assets/fonts/](assets/fonts/)).
