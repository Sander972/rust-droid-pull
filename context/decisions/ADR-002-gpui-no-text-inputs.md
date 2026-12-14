---
type: decision
status: active
area: ui
tags:
  - context
  - adr
---

# ADR-002: GPUI 0.3 with no text inputs

## Status

Accepted.

## Context

Native Windows UI in Rust. TODO: why GPUI and why no text inputs was not recorded beyond the decision itself.

## Decision

- GPUI 0.3 (`gpui_platform` is a separate crate in 0.3), all UI in `src/main.rs`, no component library.
- No text input anywhere: phone folder via a list browser, PC folder via the native folder dialog (`cx.prompt_for_paths`).

## Consequences

- The native dialog cannot be scripted in GUI tests: pre-write `settings.txt` instead ([[testing]]).
- Custom drawing for the chart uses GPUI `canvas` + `PathBuilder::arc_to` + `paint_path` ([[storage-chart]]).

## Alternatives considered

- TODO: not recorded in the old docs.

## Related files

- `src/main.rs`
