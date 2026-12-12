# RustDroidPull

Copy a folder from an Android phone to a folder on your PC over USB, with progress, speed, ETA and retry. A native desktop app written in Rust: [GPUI](https://gpui.rs) for the window, [libadb](https://crates.io/crates/libadb) to talk to the phone directly over USB, no `adb.exe` needed.

Sync is one-way and incremental: only files that are new or changed on the phone (different size, or modification time off by more than 2 s) are copied. Nothing on the phone is changed or deleted, and nothing on the PC is deleted; a PC copy that differs from the phone's is overwritten.

## Use

1. Enable USB debugging on the phone and connect it with a USB cable.
2. Make sure nothing else holds the phone: libadb claims the phone's USB interface itself, so the adb server must not be running (`adb kill-server`, and close Android Studio or scrcpy). The app detects this and offers a **Stop adb server** button.
3. Start `RustDroidPull`, pick the phone, **Browse** to a phone folder, **Choose…** a PC folder and press **Sync to PC**.

The app reuses the key in `%USERPROFILE%\.android\adbkey` (`~/.android/adbkey` elsewhere), so a phone that already trusts this PC for adb does not ask again; without one, a key is created and the phone asks to allow it once. The last folders are remembered in `%APPDATA%\RustDroidPull\settings.txt`.

## Details

- **Retry:** each file gets 3 attempts with a fresh connection in between (2 s, then 4 s pause). Files that still fail are listed; **Retry** runs the sync again, which copies only what is still missing.
- **Safe partial files:** a file is downloaded to `<name>.rdp-part` and renamed into place only when complete, with the phone's modification time.
- **Excluded by default:** hidden files and folders (`.*`), `.thumbnails`, `.trashed-*`, `*.tmp`, `*.log`, `node_modules/`, `build/`, `logs/`. An `exclude.txt` (gitignore syntax) next to the executable replaces this list.
- Symlinks and special files on the phone are skipped. Folders the phone does not let adb read show up empty.

## Build

```console
cargo build --release
```

The executable is `target/release/RustDroidPull.exe`.

## Develop

```console
cargo test
cargo run --example probe -- /sdcard            # list phones and a phone folder
cargo run --example pull -- /sdcard/DCIM D:\x   # headless sync with progress output
```

Both examples need a connected phone and a stopped adb server.
