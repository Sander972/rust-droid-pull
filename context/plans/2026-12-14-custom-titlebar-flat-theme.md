# Custom title bar, flat UI, theme switch: implementation plan

**Goal:** custom title bar with tabs, centred status and caption buttons; flat sections with colour roles; System / Light / Dark theme.

**Spec:** `context/designs/2026-12-14-custom-titlebar-flat-theme.md`

All changes are in `src/main.rs` (the UI is one file by design). Executed inline by the main session.

## Global constraints

- No new dependencies. Caption and theme glyphs from the `Segoe Fluent Icons` font (Windows 11).
- Window drag/min/max/close via `div().window_control_area(..)` only on non-clickable parts: GPUI returns the first control hitbox under the mouse, so a `Drag` area over the tabs would swallow their clicks.

## Tasks

1. **Theme:** replace the colour constants with `struct Theme { bg, surface, line, fg, muted, sync, storage, bad, warn }` and `const DARK`/`LIGHT`; a thread-local current theme read with `t()`, set at the top of `render` from `enum Mode { System, Light, Dark }` and `window.appearance()`. `Mode` saved as settings line 4 (`system`/`light`/`dark`); `observe_window_appearance` triggers a redraw. Verify: `cargo build`, launch, toggle the switch.
2. **Title bar:** `TitlebarOptions { appears_transparent: true }`; bar 40 px: left half = icon (`assets/icon.png` embedded), name, version, tabs, drag filler; centre = status (drag unless it has an action); right half = drag filler, theme switch, Min/Max(Restore)/Close (46 px, Close hover red). Old header row removed. Verify: screenshot, drag/maximise by hand.
3. **Flat sections + colour roles:** `card()` loses border/background; sections get `heading(text, colour)` with a 3 px accent bar; Sync and progress separated by a divider. `button(id, label, enabled)` is neutral; `accent(button, colour, filled)` colours it (Sync to PC green filled, Scan blue filled, Rescan blue outline, Add to sync green outline, Add to delete list / Delete all red, confirm Delete red filled). Phone row only with 2+ phones. Confirm dialog keeps a raised surface. Verify: `cargo clippy --all-targets` clean, `cargo test`, screenshots of both pages in both themes.
4. **Docs:** update `context/current-state.md`, `context/features/connection-badge.md`, `context/guides/testing.md` (click coordinates: badge is now in the 40 px title bar). Commit.
