# Custom title bar, flat UI, light/dark theme

Approved by the user 2026-12-14.

## Intent

Free vertical space and modernise the look: drop the native caption and the app's own header row, replace cards with a flat layout where colour tells functions and actions apart, and add light/dark themes.

## Design

- **Title bar** (custom, `TitlebarOptions { appears_transparent: true }`): left = app icon, "RustDroidPull", version, Sync/Storage tabs; centre = connection status dot + text (phone name when connected), plain text, clickable only in the states that have an action (adb server in use, error, tap-Allow prompt); right = 3-way theme switch (System / Light / Dark) and Min / Max / Close buttons. Empty title-bar space is `WindowControlArea::Drag`, buttons use `Min/Max/Close` so Windows hit-testing (Snap Layouts, double-click maximise) stays native.
- **Flat layout**: no cards; sections get an uppercase label with a coloured accent mark and are separated by spacing and thin dividers. The confirmation dialog stays a raised surface (it is a modal).
- **Colour roles**: green = Sync (primary sync button, ticks, progress), blue = Storage (scan, add to sync/delete list), red = destructive (delete) and errors, amber = warnings, neutral outline = secondary actions (Choose, Clear, Stop, Retry, Cancel).
- **Phone row** on the Sync page only shows when more than one phone is connected (the title bar already names the phone).
- **Theme**: `System` follows `window.appearance()` and updates via `observe_window_appearance`; choice saved as line 4 of `settings.txt` (`system`/`light`/`dark`, missing = system).

## Approaches

- Chosen: one `Theme` struct of colours picked at the start of each render from the mode + window appearance, kept in a thread-local read by the existing free helpers (`button`, `field`, ...), so their signatures and call sites barely change. Single UI thread, single window.
- Rejected: passing the theme into every helper (touches every call site for no gain); a GPUI `Global` theme (more plumbing for one window); keeping native caption with a dark DWM attribute (does not free the header row, which was the point).

## Non-goals

- No new dependencies, no icon font beyond Segoe Fluent Icons / Segoe MDL2 Assets already on Windows.
- Sunburst slice hues stay as they are in both themes; only the centre disc and backgrounds follow the theme.
