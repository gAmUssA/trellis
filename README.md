<img src="docs/images/icon.png" alt="trellis icon: a green lattice with a bean vine climbing it" width="96" align="right">

# trellis

[![CI](https://github.com/gAmUssA/trellis/actions/workflows/ci.yml/badge.svg)](https://github.com/gAmUssA/trellis/actions/workflows/ci.yml)

A terminal board for a [beans](https://github.com/hmans/beans) project, made
to run in a [Rex](https://www.superlogical.com/rex) pane, phone-narrow (40
columns) or desktop-wide. It groups beans by what to do next, starts agent
work from a bean (a fake agent, or a real agent team through the Rex team
lead), follows each agent's live status, and shows how much of each agent
subscription is used.

![trellis at 130 columns: the board grouped into in progress and up next, with the agents and events panels](docs/images/trellis-130.png)

Design: [docs/design.md](docs/design.md). Decisions: [docs/adr/](docs/adr/).

## Install

With Homebrew (macOS, Linux), from
[the trellis tap](https://github.com/gAmUssA/homebrew-trellis):

```sh
brew install gamussa/trellis/trellis
brew install --cask hmans/beans/beans     # macOS; on Linux take beans from its releases
```

From source, with Rust 1.88 or later (https://rustup.rs):

```sh
git clone https://github.com/gAmUssA/trellis && cd trellis
cargo build --release                     # the binary is target/release/trellis
```

Needs:

- beans 0.4 or later on PATH (https://github.com/hmans/beans)
- Rex (https://www.superlogical.com/rex) to start agents; the board itself
  works in any terminal
- Optional: `openusage` on PATH for the usage strip
  (https://github.com/robinebers/openusage)

## Quick start

```sh
trellis ~/src/my-project      # any beans project; trellis only reads it
trellis                       # the beans project around the current directory
```

From a source checkout, `./target/release/trellis tests/fixtures/sample` opens
the demo project. Quit with `q`. trellis never writes `.beans/`.

trellis draws a truecolor dashboard when the terminal supports it (Rex does);
`TRELLIS_THEME=ansi` uses the terminal's own colours instead (ADR 0006).

## Keys

| Key | Action |
|---|---|
| `↑` `↓` / `k` `j` | move |
| `g` / `G` | first / last card |
| `Ctrl-u` / `Ctrl-d`, `PgUp` / `PgDn` | half / full page |
| `Tab` / `Shift-Tab` | next / previous section |
| `Enter` | start agent work for the bean; again: jump to it |
| `R` | see recorded Rex rounds for this project, including tasks without a bean. Use ↑↓ to scroll and Esc to return |
| `Space` / `o`, click a card | read the bean: its body as rendered Markdown, with every bean above it, blockers, children and a checklist bar; again (or `Esc`) closes |
| `Ctrl-d` / `Ctrl-u`, `PgDn` / `PgUp`, wheel over it | scroll the open bean; `↑` `↓` move to the next bean |
| `n` | select the next bean whose agent needs you and focus it |
| `X` `X` | close the selected bean's agent (a team's `down`; its worktree stays), or cancel a team that is still starting and close what it opened |
| `z` | show or hide done |
| `t` | switch between sections by status and a tree by parent (milestone → epic → feature/task), with rails and each parent's `▾ done/total` children |
| `f` | in the tree: show only the selected bean's subtree; `Esc` or `f` again shows all |
| `p` | select the selected bean's parent |
| click a count tile | show only that section (IN PROGRESS, UP NEXT, …); click it again to show all |
| `1`–`6` | the same from the keyboard, in tile order (`1` NEEDS YOU … `6` DONE); from the tree, back to the sections |
| `0` / `Esc` | show all sections (`Esc` closes an open bean, then a tree focus, first) |
| `r` | reload now (also retries after an error) |
| `?` | key help |
| `q`, `Ctrl-c` | quit |

Cards with a checklist show how much of it is ticked (`☑ 2/5`); in the bean
view `- [x]` items read `✓` and struck through, `- [ ]` items `☐`. A click
only opens a bean: starting an agent stays on Enter.
Where the board is too narrow for both, the CHECK column gives way to PARENT.
A bean's milestone shows even when an epic sits between them: in a MILESTONE
column on a wide board, and after the age on a narrow one (its id, `◆ m1a0`,
when the title doesn't fit). On a bordered
board, the bottom edge shows the selected bean's path, such as
`◆ Milestone 1 › ◇ Agent dispatch`.

The board reloads by itself within a second of any bean file changing.
trellis takes the mouse for tile and card clicks and the wheel; to select text in its
pane, hold your terminal's selection modifier (Shift in most terminals).
`--select BEAN_ID` starts with that bean selected, and `--tree` starts in the
tree.

## Agents

Run trellis inside a Rex pane to start agents. Enter on a bean starts an
agent team through the Rex team lead (see Teams below); Enter again jumps to
it. Every program trellis launches runs without the six API-key variables,
so agents use subscriptions. Done, draft and blocked beans, milestones and
epics are refused with a reason in the footer.

`trellis --demo` swaps in a stand-in instead: Enter opens a tab labelled
`trellis:<bean id>` running `fake-agent.sh` (from `scripts/`, or
`share/trellis/` when installed), which calls no model and writes nothing
(ADR 0003, ADR 0013). Use it to try trellis without a team lead.

The agent slot follows the agent's own status (Rex program status, OSC 7501):
`◐` working, `⚑` waiting on you, `✗` failed, `✓` done, `·` idle, `◌` no status
yet. Beans whose agent waits or failed move to NEEDS YOU at the top, with the
agent's question on the card. From 110 columns an AGENTS and EVENTS panel
sits beside the board.

### Teams

Enter starts an agent team through the Rex team lead (ADR 0007, ADR 0013):
`up`, then `spawn --role dev`, then `assign` with a brief made
from the bean. The team opens in its own Rex session. The card follows the
worker; Enter again focuses it and switches the app to that session; `X X`
runs `down`.

| Variable | Default |
|---|---|
| `TRELLIS_TEAM_BIN` | coding-policy's `skills/rex-teamlead/rex-team.sh`, from `~/projects/coding-policy` or a Codex ACR installation in `~/.codex/skills/acr__gamussa__coding-policy__rex-teamlead` |
| `TRELLIS_ROUND_HOME` | Additional read-only board. Defaults to `REX_TEAM_HOME` or `~/.rex-team`. Set to an empty string to disable it. |
| `TRELLIS_TEAM_HOME` | `~/.local/state/trellis/rex-team` (trellis's own team state, never a lead's) |
| `TRELLIS_TEAM_AGENT` | `claude` |
| `TRELLIS_TEAM_SAFE` | unset: trellis passes `--safe`, so the agent asks before edits and commands and trellis shows each question as NEEDS YOU. `0` starts workers allow-all, with no prompts |

Teams start in any project inside a git repository: the lead gives the worker
its own worktree and branch, so your checkout is not touched. Only one team
runs at a time. The worker's questions show on its card as NEEDS YOU; Enter
jumps to its tab to answer.

Prompts need a recent team lead. From coding-policy 2.9.0, `--safe` makes
Claude ask even when your `~/.claude/settings.json` sets
`permissions.defaultMode` to `bypassPermissions`; an older lead lets that
setting win, and the worker runs without prompts. Grok and Codex need 3.5.0;
Codex asks only to go beyond its workspace sandbox, not for each command. The
lead refuses to start agy, pi and copilot with `--safe`.

To try teams on a scratch project first:

```sh
scripts/make-team-fixture.sh          # prints {"path": ...}, a fresh git repo outside this one
```

If the worker stops at a startup dialog (trusting the worktree), the card
moves to NEEDS YOU. Answer the dialog in its tab, then press Enter on the card
again and trellis sends the brief.

A start gets 5 minutes in all, then trellis stops waiting and the card asks for
you. `X X` on the card cancels it sooner.

### Rex rounds

Press **R** to see the most recent recorded activity for each round, with
requests for attention first. The list includes rounds started outside Trellis.
A task named after a bean or `tr-<bean-id>` also appears on that bean's card.
Press **Space** for its branch, workers, check timings, verdicts, repairs used,
decisions and PR status where reported. **n** selects the next waiting bean
and opens its details when it has no agent tab.

These are snapshots. A worker assignment does not prove the process is
running. Only the lead can report decisions and releases. The board never
calls a model or grants approval. When the board is unavailable, the next
refresh drops its detail and the ordinary Beans view keeps working.

### Usage strip

The line under the header shows each agent subscription's most used limit,
such as `claude █····· 19% wk`. A figure that is stale, expired or missing
shows as `?`, never as free capacity. Trellis polls the board every ten
seconds or usage alone every minute in demo mode.
`openusage` itself never refreshes or signs in.

By default the figures come from the team lead's `rex-team.sh board`
(coding-policy 2.5.0 or later), one per agent kind, such as `agy ? stale`. If
the lead has no board, trellis reads `openusage` itself and says so in
EVENTS. In `--demo` it always reads `openusage` (ADR 0008, ADR 0010).

## Open trellis from Rex

`rex/trellis.lua` adds two palette actions: `trellis_board` (Enter starts a
team) and `trellis_demo` (Enter opens the stand-in agent); `trellis_team`
stays as an alias of `trellis_board`. Each opens trellis in a split beside the focused terminal,
for its directory. trellis never edits your Rex config. It prints the lines
to add, with the paths of the trellis you run:

```sh
trellis rex-snippet     # ./target/release/trellis rex-snippet from a checkout
```

Put them in `~/.config/rex/init.lua`, then run `rex config reload`. With
Homebrew on Apple Silicon they are:

```lua
package.path = package.path .. ";/opt/homebrew/share/trellis/?.lua"
require("trellis").setup{
  bin = "/opt/homebrew/bin/trellis",
  -- key = "ctrl+space>b",   -- optional: a key that opens the board
  -- tree = true,            -- optional: open in the tree by parent
}
```

Homebrew's paths stay the same when trellis is upgraded.

`rex config check rex/example-init.lua` shows what it loads.

## Develop

trellis tracks its own work with beans: `trellis .` from the checkout opens
its board, and `AGENTS.md` tells coding agents how to use it.

```sh
cargo test                                   # unit, contract, snapshot and script tests
cargo clippy --all-targets -- -D warnings
cargo fmt --check
shellcheck scripts/*.sh
```

- `cargo test` needs `beans` and `lua` on PATH. The contract tests run the
  real beans CLI against `tests/fixtures/sample`; the Lua tests load
  `rex/trellis.lua`.
- Snapshots live in `tests/snapshots/`. After an intended UI change, run
  `TRELLIS_UPDATE_SNAPSHOTS=1 cargo test` and review the diff before committing.
  The same variable re-records `tests/fixtures/sample.json` from the real CLI.
- `scripts/make-fixture.sh` regenerates the fixture projects.
- `scripts/capture.sh NAME COLS ROWS [--keys KEYS] -- COMMAND...` runs a
  command in a temporary Rex session of exactly that size and saves
  `docs/captures/NAME.html` and `.txt`.

## Platform-bound tests

Rex is a desktop app that CI runners cannot host, so these run only on a
machine with Rex, by hand:

- `cargo test -- --include-ignored`, which adds the one test that loads
  `rex/example-init.lua` through `rex config check` (a pass: 3 actions, 1
  binding, no errors);

- `scripts/capture.sh`, `scripts/demo-live.sh`, `scripts/demo-team.sh` and
  `scripts/prove-real-team.sh`;
- the `CliRex` calls in `src/rex.rs` (`rex run`, `session.list_blocks`,
  `session.focus_block`, `client.perform session.select`, `program_status`,
  `rex events --all`), and `CliTeam` against a real team lead;
- the terminal loop in `src/main.rs`.

Their deterministic parts are unit-tested: argv building, JSON and event
parsing on output recorded from a real Rex (`tests/fixtures/rex/`), the team
lead's JSON and error envelope, and all board, app and view logic. The manual
check is to run from a Rex pane:

```sh
scripts/demo-live.sh 40 30 && scripts/demo-live.sh 130 36      # fake agent tabs
scripts/demo-team.sh 40 32 && scripts/demo-team.sh 130 36      # teams, fake lead
TRELLIS_TEAM_SAFE=0 scripts/prove-real-team.sh path/to/rex-team.sh   # one real team, in a scratch project
```

A pass is `{"ok":true,...}` from each run. Each step's screen is saved in
`docs/captures/` (not committed). Every demo runs in a Rex session of its own and closes what
it opened.

## Dependencies

Pinned in `Cargo.toml` and `Cargo.lock` (committed): ratatui 0.30.2 (with its
crossterm 0.29), serde 1, serde_json 1, unicode-width 0.2.3. Dependabot
proposes cargo and GitHub Actions updates monthly
(`.github/dependabot.yml`). CI pins beans to the version in
`.github/workflows/ci.yml` (`BEANS_VERSION`); raise it there by hand when beans
releases, in a change of its own.

## Releases

Push a tag `vX.Y.Z` matching `Cargo.toml`'s version. The release workflow
builds macOS and Linux binaries, publishes them with checksums on the GitHub
release, and writes the Homebrew formula to
[gAmUssA/homebrew-trellis](https://github.com/gAmUssA/homebrew-trellis)
(`scripts/formula.sh`). That last step needs the `HOMEBREW_TAP_DEPLOY_KEY` secret:
the private half of a write deploy key on the tap repo
([ADR 0015](docs/adr/0015-push-the-tap-with-a-deploy-key.md)).
Without it the release still publishes and the job warns that the tap was
not updated.

## License

MIT. See [LICENSE](LICENSE).
