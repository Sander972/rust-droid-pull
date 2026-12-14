---
type: decision
status: active
area: adb
tags:
  - context
  - adr
---

# ADR-001: libadb 0.9 over direct USB

## Status

Accepted (chosen by the user).

## Context

Need an ADB client from Rust on Windows with streaming file transfer and progress.

## Decision

Use `libadb` 0.9 (tarigo/libadb): ADB wire protocol directly over USB via `nusb`, no `adb.exe`.

## Consequences

- App must **claim the phone's USB interface**: cannot work while the adb server, Android Studio or scrcpy hold the phone. The app detects a running adb server and offers to stop it ([[connection-badge]]).
- Must manage its own host key: [[known-issues]] (key-creation bug workaround).
- Only one USB operation at a time ([[constraints]]).

## Alternatives considered

- ImKKingshuk/Rust-ADB (user's first pick): broken. Passes the whole command as one arg to `adb.exe` (adb answers `unknown command devices -l`), unquoted paths, no progress. The crates.io crate `rust-adb` is an unrelated project.
- `adb_client` (cocool97): talks to the running adb server, so no USB conflict. Recommended, but the user chose libadb.

## Related files

- `src/adb.rs`, [[architecture]]
