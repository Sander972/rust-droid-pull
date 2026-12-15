---
type: design
status: draft
area: platform
tags:
  - context
  - design
---

# Linux support

## Intent

Make Linux an official platform: same app and features as on Windows, with downloads on each GitHub release and install steps in the README. Who the Linux version is mainly for was not settled; the design assumes anyone who finds the project, including people who have never heard of udev.

## Goals

- The app opens, connects, syncs and scans on a Linux desktop, Wayland or X11.
- Someone whose system blocks USB access learns why inside the app and gets the command that fixes it.
- Each release has a `.deb` and a `.tar.gz` next to the Windows files.

## Non-goals

- AppImage, Flatpak, Snap, RPM, an apt repository, ARM builds, macOS.
- Automatic updates on Linux.

## Must not happen

- Any change in how the Windows app looks or behaves, except where noted below (none planned).
- The app running `sudo`, or asking for a password.
- Any new write to the phone: the Storage delete list stays the only one.

## What was tested before this design (WSL2, Ubuntu 22.04, OnePlus 8 Pro over usbipd, 2026-12-15)

- Builds without code changes; 14 unit tests pass. Headless `pull` copied 272 MB at about 38 MB/s with the right timestamps; a second run copied nothing.
- The window opens only with the `wayland`/`x11` features of `gpui_platform`; without them GPUI silently runs headless.
- 2 of 12 connections failed with a USB error (STALL or hardware fault) and the phone re-enumerated. One sync failed the same way.
- The phone reports `ID_USB_INTERFACES=:060101:ff4201:`, so the udev match below fits it. Whether the rule grants access was not tested.

## Approaches

USB access (decided by the user: the app explains it and gives the command):

- **In-app warning with the command (picked):** works for every distribution and download type.
- Only document it in the README: people would see a bare "permission denied" first.
- Only let the package install it: does not help `.tar.gz` users.

Downloads (decided by the user: both):

- `.tar.gz` only: least work, no menu entry.
- **`.tar.gz` and `.deb` (picked):** adds menu entry, uninstall and the udev rule on Debian/Ubuntu; one more package to check per release.

Title bar (builder's call):

- **Keep the custom title bar and wire its buttons for Linux (picked):** same look on both systems. The app must handle buttons, dragging and resizing itself.
- Ask the desktop for its own title bar: less code, but GNOME on Wayland does not offer one, so the custom one is needed anyway.

## Design

### Build

`Cargo.toml`: for Linux targets only, enable `wayland` and `x11` on `gpui_platform`. The Windows dependency stays as it is.

### USB access warning

- `adb::connect_watched` turns a permission-denied error when opening the device into a new `ConnectError::NoPermission`, and the UI gets a matching `Link::NoPermission`. Listing phones needs no permission, so the app still knows a phone is there.
- It shows only when access is actually refused. Anyone with a working rule never sees it, and neither does anyone on Windows.
- Badge: "Linux is blocking USB access". On the Sync page a panel replaces the folder list:

```
⚠ Linux is blocking access to your phone

Your phone is plugged in, but Linux only lets the administrator talk to USB devices directly. RustDroidPull needs that access to copy files.

Run this once in a terminal (it asks for your password):
  <command>
[ Copy command ]  [ Check again ]

What it does: adds a small rule file that lets the person logged in at this computer use Android phones with USB debugging on, then reloads the rules so it works right away. It changes nothing on the phone.
To undo it: sudo rm /etc/udev/rules.d/70-rustdroidpull.rules
```

- Command:

```console
echo 'SUBSYSTEM=="usb", ENV{ID_USB_INTERFACES}=="*:ff4201:*", TAG+="uaccess"' | sudo tee /etc/udev/rules.d/70-rustdroidpull.rules && sudo udevadm control --reload && sudo udevadm trigger --subsystem-match=usb
```

- `ff4201` is the USB debugging interface on every Android phone, so no list of makers is needed. `uaccess` gives access to the person logged in at the computer, not to every account. The file number must stay below 73, where systemd applies `uaccess`.
- The existing 2-second watcher keeps retrying, so the panel goes away by itself once the command has run. While it retries, the panel and badge must not flicker to "Connecting…". If the panel stays after running the command, its text suggests unplugging the phone and plugging it back in.
- The rule text lives in one file, `packaging/linux/70-rustdroidpull.rules`, used by the packages and by a unit test that checks the in-app command contains it.

### USB connection errors

On Linux, `adb.rs` opens and claims the interface with `nusb` itself, clears a halt on both bulk endpoints, then builds `UsbTransport::new(interface)`. This is a hypothesis, not a known fix: measure with at least 30 spaced connections before and after. If it does not help, take it out again, record the numbers in `known-issues.md`, and come back to the user before adding something else such as a retry.

### Window

- Request client-side decorations on Linux. GPUI's default would give a second title bar on X11 and KDE.
- GPUI ignores `WindowControlArea` on Linux, so there: minimize, maximize and close get click handlers (`minimize_window`, `zoom_window`, close the window), drag areas call `start_window_move`, double-click toggles maximize, and window edges start a resize (`start_window_resize`). Clickable parts of the title bar must keep their own clicks.
- Icons: Segoe Fluent Icons and the 📁 emoji are not on every Linux system. On Linux, draw the seven title-bar icons and the folder icon from small SVG files embedded in the program. Windows keeps its font icons.
- The log uses Consolas; on Linux use `monospace`, or a named common font if GPUI does not resolve that.

### Files and text

- Settings: `$XDG_CONFIG_HOME/RustDroidPull/settings.txt`, else `~/.config/RustDroidPull/settings.txt`. No migration, since Linux was never released.
- `exclude.txt`: next to the program as today; on Linux, if there is none, also the settings folder, because `/usr/bin` is not writable.
- adb key: on Linux, create `adbkey` readable and writable by its owner only (0600). Today it is created readable by everyone. Existing keys are left alone.
- The example path shows the system's own separator: `DCIM/Camera` on Linux, `DCIM\Camera` on Windows.

### Packages

- `RustDroidPull-<ver>-linux-x86_64.tar.gz`: the program, the rule file, icon, `LICENSE` and a short `README.txt`.
- `rustdroidpull_<ver>_amd64.deb`, made with `cargo-deb`: `/usr/bin/RustDroidPull`, a menu entry, icon, and the rule in `/usr/lib/udev/rules.d/`, which is reloaded after install. Its dependencies include the Vulkan loader, which GPUI loads at run time and automatic detection misses, and recommend `xdg-desktop-portal`, which the folder picker needs.
- Built on Ubuntu 22.04, so it needs glibc 2.35 or newer (Ubuntu 22.04, Debian 12, Fedora 36).

### Release workflow

A Linux job runs the tests, builds both files and hands them to the existing Windows job, which publishes everything in one release. If the Linux build fails, nothing is published. winget keeps matching only `-setup.exe`.

### Docs

README (platforms, Linux install, USB access, file locations), `CLAUDE.md`, and the affected files in `context/`: constraints, known issues, deployment, testing, current state. Add an ADR for the title bar and USB access choices.

## Checking it

- Unit tests: rule and command match, settings path, example path, key permissions.
- Windows: tests, clippy, and before/after screenshots of both pages.
- WSL: the app on Wayland and on X11, all window buttons, dragging, resizing; a sync started from the window; the folder picker; a Storage scan; install, run and remove the `.deb`; run from the unpacked `.tar.gz`. Remove the test rule added on 2026-12-14 first, so the warning appears.
- Deleting from the Storage page writes to the phone: test it only on a throwaway folder, after asking the user.
- **Needs a real Linux desktop:** whether the command grants access (it depends on a normal desktop login, which WSL may not have), USB reliability without usbipd, and drawing speed with a real graphics driver. Until someone has checked these, the README calls Linux support "new".
- The release workflow can only be proven by the user pushing a tag.

## Left to the builder

Icon drawings, exact spacing of the panel, how the platform differences are split in `main.rs`, and the fields of the menu entry.
