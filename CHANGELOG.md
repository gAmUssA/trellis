# Changelog

## 0.5.0 — 2026-12-25

### Added

- `trellis rex-snippet` prints the `init.lua` lines that load trellis in Rex, with the paths of the installed copy.
- The board names the milestone a bean belongs to, even through an epic, where there is room.
- The board's bottom edge shows the selected bean's path from the top, such as `◆ Milestone 1 › ◇ Agent dispatch`.
- `--tree`, or `tree = true` in the Rex setup, opens trellis in the tree by parent.

### Changed

- An open bean lists every bean above it instead of only its parent.

## 0.4.0 — 2026-12-24

### Added

- Press X twice on a card whose team is still starting to cancel it and close what it opened.

### Changed

- A team start gets 5 minutes in all, then the card asks for you.
- When the board is too narrow for both, the CHECK column gives way to PARENT.
- The README names the team lead versions that keep approval prompts when Claude's own settings bypass them.

### Fixed

- Report a `.beans.yml` that cannot be read instead of falling back to the defaults.
- Avoid a panic at start-up on a machine that has only just booted.
- Return an error instead of panicking when there is no Rex event command to run.

## 0.3.0 — 2026-12-16

### Added

- Press R to see recorded Rex rounds in the current repository, with requests for attention first.
- Open a bean to see the matching round's workers, branch, checks, repair allowance, decisions and release status when reported.
- Use the optional read-only lead board alongside teams started by Trellis.

### Changed

- Look for the Codex ACR installation of the Rex lead when there is no coding-policy checkout.
