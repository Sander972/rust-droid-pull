---
type: feature
status: active
area: ui
tags:
  - context
  - feature
---

# Connection badge

## Summary

Status in the centre of the custom title bar that tracks the phone connection and offers a one-click fix per state. Plain text (and a window drag area) while it has no action; outlined and clickable only in the states that have one.

## Status

Done. All states device-verified except **No phone detected**.

## Key files

- `src/main.rs` (`badge()`, `_watch`, `check_connection`, `Link`), `src/adb.rs` (`list_phones`, `adb_server_running`, `connect_watched`, `WatchedKey`)

## Behavior

- `_watch` every 2 s while idle: `list_phones` + `adb_server_running`; `phones_seen` decides whether to `check_connection`.
- States (text → click action):
  - **Connected · phone name**: ready.
  - **adb server is using the phone · click to stop it**: runs `adb kill-server`. Android Studio / scrcpy must be closed by the user.
  - **Tap Allow on the phone's USB debugging prompt** (yellow): phone does not trust the key yet. Click restarts the attempt, which shows the prompt again.
  - **Linux is blocking USB access** (Linux only): opening the USB device was refused. Click opens the Sync page, where a panel replaces the folder tree with the reason, the command (**Copy command**), **Check again** and how to undo it. It stays steady while the watcher retries (`blocked()`) and goes away once the phone answers.
  - **No phone detected**.
  - **Connection error · click to retry**, details under the phone list.
- In-flight check is a `Task`; dropping it cancels the attempt and frees the USB claim.

## Edge cases

- libadb waits for "Allow" with no timeout: check stays pending ([[known-issues]]).
- Real sync `Phase::Error` or failed folder listing → link reset to `Searching`; an estimate error leaves the link alone.

## Open questions

- Badge shows label + serial; the phone chip row now only shows with 2+ phones, so the duplication is gone in the usual case. Show just the name?

## Related decisions

- [[ADR-001-libadb-direct-usb]]
