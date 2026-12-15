---
type: feature
status: active
area: ui
tags:
  - context
  - feature
---

# Traces

## Summary

The lines from each ticked phone folder through the hub to its PC folder. They show where files go, which folder is copying, and how fast.

## Key files

- `src/trace.rs` (geometry, unit tests), `src/wires.rs` (drawing and clock), `src/readout.rs` (`trace`: the state of each line, `Speed`), `src/sync_page.rs` (`traces`, `port`, bounds)

## Behavior

- States (`readout::Trace`): Planned = dots drifting at 9 px/s, Checking = dots with one running pulse, Copying = solid with glowing packets (only the live folder), Finished = solid and faint (copied, or up to date).
- Packets follow the speed of the last 2 s (`flow`). When no byte arrived for 2 s, the packets and the hub's pulse disappear: after a pulled cable the engine still retries for some seconds.
- Lanes: above the hub the topmost row takes the rightmost lane, below it the leftmost, so lines cross only inside the hub. 12 px apart, squeezed to fit 104 px.
- A new line draws itself in from the phone, an unticked one leaves toward the PC, lanes glide to their new place.
- A port scrolled out of view: the line starts at the panel's edge at 35 %. Ticked folders inside a closed one start at that row.
- No ports (no phone): no lines.

## Clock

- Frames are requested only while something moves. The idle drift uses a 50 ms timer and runs only while the window is active. No frames while the window is not visible.
- Animations off: no frames at all, packets stand still, changes are instant.
- Measured 2026-12-15 (release, 12 threads, share of the whole CPU): idle 0.3 %, minimized 0.1 % (the USB check), copying 1.7 %, animations off 0.0 % idle. Sync of 807 files, 1.15 GB: 30.2 s in the app, 30.3 s with `examples/pull`.

## Edge cases

- GPUI's `PathBuilder` has no dash offset, so dots and packets are cut from the line and drawn as pieces, all of one colour in one path.
- Packets keep their phase in periods, not in pixels: the period changes with the speed, and they would jump.

## Related

- [[sync]], [[settings]] (Animations), [[constraints]]
