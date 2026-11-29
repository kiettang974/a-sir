# ASR Studio Design System (`Sáng Thanh Lịch · Cobalt / Slate`)

**Approved:** 2026-11-26 · **Owner:** `kietta` · **Status:** Visual reference for the Rust/egui migration. The CSS token implementation described below belonged to the retired web UI.

## Aesthetic World
The cool-slate sidebar (`--paper`) keeps the recording queue distinct from the light canvas (`--sheet`) for reading transcripts and editing meeting notes. White cards (`--card`) and dark slate text (`--ink`) keep the focus on the transcript. Cobalt (`--accent`) marks primary actions, selection, timestamps, and table headers.

Dial: ENERGY 1 / RHYTHM 1 / MOTION 1

## Semantic Tokens (historical web UI)
- **Surfaces:** `--paper` (`#f1f5f9`), `--paper-hover` (`#e2e8f0`), `--sheet` (`#fafbfd`), `--card` (`#ffffff`), `--card-selected` (`#f5f8ff`), `--row-alt` (`#f8fafc`)
- **Ink:** `--ink` (`#0f172a`), `--ink-soft` (`#475569`), `--ink-faint` (`#58697f`), `--on-accent` (`#ffffff`)
- **Intent / Semantic:** `--accent` (`#1d4ed8`), `--accent-hover` (`#1e40af`), `--accent-soft`, `--accent-ring`, `--fail` (`#c32020`), `--fail-soft`, `--warn` (`#a84c08`), `--warn-soft`
- **Interactive washes:** `--selection`, `--hover-wash`, `--hover-subtle`, `--line-hover`, `--scroll-thumb`, `--scroll-thumb-hover`
- **Rules & Elevation:** `--rule` (`#e2e8f0`), `--rule-strong` (`#cbd5e1`), `--control-border` (`#748296`), `--shadow-sm`, `--shadow-menu`
- **Radii:** `--radius-sm` (`5px`), `--radius-md` (`8px`), `--radius-lg` (`10px`)
- **Typography:** `--ui` (`Be Vietnam Pro`), `--read` (`Literata`)

## Typography & Reading Measure
- **UI Chrome:** `Be Vietnam Pro`, fixed scale (`12px`–`16px`), `-0.015em` heading tracking, `tabular-nums` on all timestamps/durations/percentages/indices.
- **Editorial Reading:** `Literata` serif at `16.5px / 1.8` (`66ch` measure) for transcripts and `15.5px / 1.65` for meeting notes.

## Rules & Governance
The old web-specific CSS and slot rules are historical. Apply the semantic intent (contrast, readable transcripts, explicit states, keyboard access) in native egui widgets and AccessKit.
