<div align="center">

<img src="assets/icon.png" alt="RustDroidPull icon" width="160">

# RustDroidPull

**Pull a folder from your Android phone to your PC over USB, incrementally, with progress, speed, ETA and retry.**

![Rust 2024](https://img.shields.io/badge/Rust-2024-b7410e?logo=rust&logoColor=white)
![Windows](https://img.shields.io/badge/Windows-native-0078d4?logo=windows&logoColor=white)
![GPUI](https://img.shields.io/badge/UI-GPUI-2b2f36)
![No adb.exe](https://img.shields.io/badge/adb.exe-not%20needed-3ddc84?logo=android&logoColor=white)
![License: MIT](https://img.shields.io/badge/license-MIT-green)

</div>

---

A native Windows desktop app written in Rust: [GPUI](https://gpui.rs) for the window, [libadb](https://crates.io/crates/libadb) to talk to the phone directly over USB, no `adb.exe` needed.

## ✨ Highlights

| | |
|---|---|
| 🔁 **Incremental sync** | Only files that are new or changed on the phone (different size, or modification time off by more than 2 s) are copied. |
| 🛡️ **One-way and safe** | Sync never changes or deletes anything on the phone, and never deletes on the PC; a PC copy that differs from the phone's is overwritten. |
| 📊 **Storage page** | A sunburst chart of `/sdcard` to see what fills the phone, with a delete list for what you no longer need. |
| ✅ **Backup check** | The delete list is the only thing that deletes on the phone, after a confirmation that says which files are not yet on the PC. |
| 🔌 **Direct USB** | libadb + nusb claim the phone's USB interface; no adb server, no Android SDK. |
| 🔄 **Retry and safe partials** | Each file gets 3 attempts with a fresh connection; downloads land in `<name>.rdp-part` and are renamed only when complete. |

## 🚀 Use

1. Enable USB debugging on the phone and connect it with a USB cable.
2. Start `RustDroidPull` and watch the connection badge at the top right. It checks USB every 2 seconds and shows:
   - **Connected · phone name**: ready.
   - **adb server is using the phone · click to stop it**: libadb claims the phone's USB interface itself, so the adb server must not hold it. Clicking runs `adb kill-server`; close Android Studio or scrcpy yourself.
   - **Tap Allow on the phone's USB debugging prompt**: the phone does not trust this PC's key yet. Clicking shows the prompt again if it was dismissed.
   - **No phone detected**, or **Connection error · click to retry** with the details under the phone list.
3. Tick the phone folders to copy in the folder tree, **Choose…** a PC folder, check the estimate (files, size, time) and press **Sync to PC**. Each folder lands under the PC folder with its phone path, e.g. `DCIM\Camera`.

Upgrading from v0.1.0: the PC folder now mirrors phone paths (`DCIM\Camera`): move existing copies there once to avoid re-downloading them.

The app reuses adb's own key, `%USERPROFILE%\.android\adbkey` (`~/.android/adbkey` elsewhere, or `$ANDROID_USER_HOME/adbkey` when that is set), so a phone that already trusts this PC for adb does not ask again; without one, a key is created and the phone asks to allow it once. The last folders are remembered in `%APPDATA%\RustDroidPull\settings.txt`.

## 🔍 Details

- **Retry:** each file gets 3 attempts with a fresh connection in between (2 s, then 4 s pause). Files that still fail are listed; **Retry** runs the sync again, which copies only what is still missing.
- **Safe partial files:** a file is downloaded to `<name>.rdp-part` and renamed into place only when complete, with the phone's modification time.
- **Excluded by default:** hidden files and folders (`.*`), `.thumbnails`, `.trashed-*`, `*.tmp`, `*.log`, `node_modules/`, `build/`, `logs/`. An `exclude.txt` (gitignore syntax) next to the executable replaces this list.
- Symlinks and special files on the phone are skipped. Folders the phone does not let adb read show up empty.

## 🛠️ Build

```console
cargo build --release
```

The executable is `target/release/RustDroidPull.exe`, with the app icon from `assets/icon.ico` embedded by `build.rs`.

## 🧪 Develop

```console
cargo test
cargo run --example probe -- /sdcard            # list phones and a phone folder
cargo run --example pull -- /sdcard/DCIM D:\x   # headless sync with progress output
```

Both examples need a connected phone and a stopped adb server.

See [context/](context/project-overview.md) for the design, decisions, test procedures and open items.
