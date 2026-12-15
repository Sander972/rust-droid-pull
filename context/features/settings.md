---
type: feature
status: active
area: ui
tags:
  - context
  - feature
---

# Settings

## Summary

The Settings page (gear in the title bar) and `settings.txt`. Every change applies at once and is saved.

## Key files

- `src/settings.rs` (`Settings`, parsing, checks, unit tests), `src/settings_page.rs` (the page), `src/main.rs` (`apply`, `go`, `toggle_settings`)

## Behavior

- Page: Theme (System, Light, Dark), Accent color (6), Window transparency, Animations, Default PC folder, version. The gear toggles between Settings and the page before it; Escape leaves.
- File, in `paths::config_dir()`: lines 1 to 4 are those of 0.2.0 (phone folders relative to `/sdcard`, tab-separated; default PC folder; measured sync rate in weighted bytes/s, may be empty; theme). Then `key=value` lines: `accent`, `glass`, `motion` (`on`/`off`) and one `dest=<phone path><TAB><PC path>` per folder. Unknown keys are ignored.
- Defaults: `<user folder>/PhoneBackup` (created only by a sync), transparency on except on Linux (most desktops do not blur), animations as in the Windows "Animation effects" switch (`system_motion`, only until something is saved).
- `changed(edit)` refuses an edit after which two ticked folders would use the same or a nested PC folder, and says who uses it. `toggled(rel)` drops a remembered destination that now clashes before refusing. Unticking a folder keeps its destination.
- The refusal shows where the change was made: in the "This PC" header, or under the default folder on the Settings page, until the next change or page. The message for a folder dialog that cannot open (Linux without a portal) uses the same place.
- The default folder and the destinations cannot change during a real sync.

## Edge cases

- A hand-edited file with clashing destinations: those `dest` entries are dropped. A ticked folder inside another ticked one is dropped too.
- `accent` and the rest are written on the first save, so a 0.2.0 file keeps working until then, and 0.2.0 still reads the new file.

## Related decisions

- [[ADR-009-pc-folder-per-phone-folder]], [[ADR-002-gpui-no-text-inputs]]
