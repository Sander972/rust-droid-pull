---
type: decision
status: active
area: platform
tags:
  - context
  - adr
---

# ADR-008: Linux keeps the custom title bar, and the app explains blocked USB access

## Status

Accepted (design approved by the user, 2026-12-15). Built and tested in WSL; a real Linux PC is still to be tried ([[current-state]]).

## Context

On Linux GPUI ignores the title-bar areas that make the Windows buttons work, and a normal user may not open a phone's USB device until a udev rule allows it.

## Decision

- Same custom title bar on both systems; on Linux the app handles moving, resizing and the window buttons itself.
- When opening the phone is refused, the app says why and shows the command that adds a udev rule, with a copy button, an explanation and how to undo it. The app never runs it (asked for by the user).
- The rule matches the USB debugging interface (`ff4201`), not phone makers, and uses `uaccess`, so only the person logged in at the computer gets access. The file number must stay below 73, where systemd applies `uaccess`.
- Downloads: `.deb` (installs the rule itself) and `.tar.gz`.

## Consequences

- Small per-platform branches in `main.rs` (`const LINUX`).
- The rule exists twice, as a packaged file and inside the command; a unit test keeps them equal.
- `uaccess` needs a desktop login seat: it does nothing over SSH or in WSL.

## Alternatives considered

- The desktop's own title bar: GNOME on Wayland does not offer one, so the custom one would be needed anyway.
- `MODE="0666"`: simpler, but every account on the computer could use the phone.
- Clearing halted USB endpoints when connecting: made connections fail more often, removed ([[known-issues]]).

## Related files

- `src/main.rs`, `src/udev.rs`, `src/adb.rs`, `packaging/linux/`
