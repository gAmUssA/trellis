# 0006 — Truecolor dashboard theme

- Status: accepted
- Date: 2026-12-08
- Supersedes the colour rule in ADR 0001's consequences ("named ANSI colours
  only"); the rest of 0001 stands.

## Context

The operator asked for trellis to look like the Rex dashboard TUIs in
https://x.com/agrande/status/2129969935917228267. Those are a green-black
canvas, mint and emerald shades with slate blues, dim uppercase labels over
bright counts, a segmented status bar, thin titled panels, an events log and
numbers that count up on start. Named ANSI colours cannot give a consistent
palette like that: the terminal theme remaps every one of them.

## Decision

- `src/theme.rs` holds two themes. `rich` is truecolor and paints its own
  canvas. `ansi` uses named colours and leaves the background to the
  terminal.
- trellis picks `rich` when `COLORTERM` is `truecolor` or `24bit` (Rex sets it),
  otherwise `ansi`; `TRELLIS_THEME=rich|ansi` overrides.
- The layout is a breadcrumb header with a status dot, a counts strip, a bar of
  the board by status, a bordered BOARD panel, and from 110 columns AGENTS and
  EVENTS panels. Narrow panes keep two-line cards without borders.
- Counts and the bar grow in over 700 ms after the first load (eased); the
  render function takes the progress as `App.anim`, so tests render at 1.0.

## Consequences

- Easier: the same look in every terminal with truecolor; the events log makes
  agent activity visible at a glance.
- Harder: a light terminal theme shows the dark canvas, unless
  `TRELLIS_THEME=ansi`.
- Later work must honour: every colour comes from `Theme`, never a literal in
  the view, so both themes stay complete.
