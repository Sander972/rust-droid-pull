---
type: feature
status: active
area: ui
tags:
  - context
  - feature
---

# Phone states

## Summary

While the phone cannot be used, the phone panel of the Sync page says why and offers the fix, in place of the folder tree. The Storage page shows the same while nothing has been scanned. (Until 2026-12-15 this was a badge in the title bar, hence the file name.)

## Key files

- `src/sync_page.rs` (`phone_notice`, `usb_access_panel`), `src/main.rs` (`Link`, `_watch`, `check_connection`, `blocked`), `src/adb.rs` (`list_phones`, `adb_server_running`, `connect_watched`, `WatchedKey`)

## Behavior

- `_watch` every 2 s while idle: `list_phones` + `adb_server_running`; `phones_seen` decides whether to `check_connection`.
- Notices: **Looking for phones**, **Connecting**, **Plug in your phone**, **Tap Allow on your phone** (**Show the prompt again** restarts the attempt), **Another program is using the phone** (**Stop adb** runs `adb kill-server`; Android Studio and scrcpy must be closed by the user), **Could not connect** with the error (**Try again**), and on Linux the blocked-access panel with the reason, the command (**Copy command**), **Check again** and how to undo it. That panel stays steady while the watcher retries (`blocked()`).
- The dot in the panel header is in the accent colour when the phone is usable, grey otherwise.
- During the short check after a failed sync or listing the tree stays.
- In-flight check is a `Task`; dropping it cancels the attempt and frees the USB claim.

## Edge cases

- libadb waits for "Allow" with no timeout: check stays pending ([[known-issues]]).
- Real sync `Phase::Error` or failed folder listing → link reset to `Searching`; an estimate error leaves the link alone.
- After a real sync failed, reconnecting the same phone does not start an estimate, so the error and **Retry** stay. Another phone starts fresh (`synced`).

## Related decisions

- [[ADR-001-libadb-direct-usb]], [[ADR-008-linux-window-and-usb-access]]
