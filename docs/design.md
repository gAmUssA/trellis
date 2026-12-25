# trellis — design

trellis is a terminal board for one beans project, run in a Rex pane. It shows
the project's beans grouped by what to do next, and (from slice 2) starts agent
work from a bean and follows that agent's status. Working name was beandeck.

Design target: a narrow single column first (about 40 columns, Rex for
iPhone), then a wide table layout from 80 columns up.

## Where it sits

- `beans tui` is a tree browser and editor: every bean in parent order, one
  letter for type and status, wrapping badly below 80 columns. trellis does not
  edit bean fields. It answers "what is in flight, what is next, what needs me",
  and it is the place work starts from. Editing stays in `beans tui` and the CLI.
- Inspiration: Alto (sections ready to merge / in progress / up next / done,
  Enter dispatches into a worktree and a Rex tab, Enter again jumps).

## Data

- Beans come from `beans graphql --json` run in the project directory
  (ADR 0002). One query fetches every field the board needs: id, title,
  status, type, priority, tags, parentId, blockingIds, blockedByIds, createdAt,
  updatedAt, etag. Body is fetched only for the detail drawer (slice 4).
- Unknown status, type or priority values are kept and shown plainly, never
  dropped.
- Agent status comes from Rex's Program Status Protocol (OSC 7501): the
  `program_status` block method for the current records, and
  `program_status_changed` / `program_status_removed` events from
  `rex events -s SESSION --json`. A record carries `state` (idle, working, done,
  blocked, error), `kind` (permission, question, auth), `app`, `msg` and
  `updated_at`. Slice 3.
- Usage comes from the team lead's `board` with `--team` (ADR 0010), else
  from `openusage` (`openusage.limits.v2`). A provider marked `stale`, or
  missing, shows as unknown, never as free capacity. Slice 5.

## Sections

A bean appears in exactly one section. Order on screen:

| Section | Rule | Default |
|---|---|---|
| NEEDS YOU | its agent is `blocked` or `error` (slice 3) | hidden when empty |
| IN PROGRESS | status `in-progress` | open |
| UP NEXT | status `todo`, every blocker completed or scrapped | open |
| BLOCKED | status `todo` with an open blocker | open |
| DRAFT | status `draft` | open |
| DONE | status `completed` | collapsed to its header |

- Scrapped beans are not shown; the header counts them.
- Inside a section: priority (critical, high, normal, low, deferred), then most
  recently updated first. Deferred cards render dim.
- An in-progress bean with an open blocker stays in IN PROGRESS and shows the
  blocked mark.
- A section with no beans is not drawn, except UP NEXT, which says so.

## Card anatomy

Glyphs are single-width (no emoji), so columns line up on every terminal:

| Type | Glyph | | Mark | Meaning |
|---|---|---|---|---|
| milestone | `◆` | | `⛓ 4f2a` | blocked by bean `…-4f2a` |
| epic | `◇` | | `↑ yeii` | child of `…-yeii` (wide only); the bottom edge names the selected bean's whole path |
| feature | `✦` | | `!!` / `!` | critical / high priority |
| bug | `✖` | | agent slot | reserved, 2 cells, right edge |
| task | `•` | | | |

Ids drop the project prefix in the narrow layout (`lcars-e15d` → `e15d`).
Ages are relative (`5m`, `3h`, `4d`, `7w`, `2y`) against an injected clock.

Agent slot (slice 3): `◐` working (animated), `⚑` blocked, `✓` done,
`✗` error, `·` idle, blank when no agent.

## Look (ADR 0006)

A truecolor dashboard after the Rex dashboard TUIs the operator pointed to: a
dark green-black canvas, mint and emerald for work in motion, amber for
needs-you, slate for blocked and draft. Labels are dim uppercase over bright
counts. Under the header sit the usage strip (ADR 0008), a strip of counts, a
bar of the board by status, and the board. From 110 columns AGENTS and EVENTS
panels sit beside it. Counts and the bar grow in when trellis opens.
`TRELLIS_THEME=ansi` falls back to named colours.

Selected card: an accent bar `▌` on each of its lines, a raised background,
and bold text.

## Layout at 40 columns

Two lines per card; sections are rules, not boxes. A waiting card's second
line is its agent's question. (Rendered by `tests/render.rs`, `live_40`.)

```
 BEANS / sample                  ● LIVE
 ──────────────────────────────────────
 WAIT   DOING NEXT  BLOCK DRAFT DONE
 2      1     8     1     1     3
 ██████████████████████████████████████

 ■ NEEDS YOU ──────────────────────── 2
  ✖ Board flickers on refresh
    b4d0 · ✗ failed                  ✗
  ✦ Sections grouped by what to do ne…
    f3c0 · ⚑ Allow edits for demo-f… ⚑

 ■ IN PROGRESS ────────────────────── 1
 ▌◆ Milestone 1: read-only board
 ▌  m1a0 · milestone · ! · 6d

 ■ UP NEXT ────────────────────────── 8
  • Snapshot tests at 40 and 120 colu…
    t5e0 · task · ! · 1d             ◐
  • Narrow layout drops the project p…
    t6f0 · task · 5d                 ✓
  • Odd priority is kept
    w3n0 · task · someday · 9d
  • 日本語のタイトルで幅を確認する
```

## Layout at 120 columns

One line per card in a bordered BOARD panel, with the usage strip.
(Rendered by `tests/render.rs`, `usage_120`.)

```

  BEANS  /  sample · ~/projects/demo                                                                            ● LIVE
  ────────────────────────────────────────────────────────────────────────────────────────────────────────────────────
  USAGE   claude █····· 19% wk   codex ████·· 59% wk   copilot ██···· 37% mo   gemini ? stale   grok ███··· 42% wk …
  IN PROGRESS            │ UP NEXT              │ BLOCKED              │ DRAFT                │ DONE
  2                      │ 9                    │ 1                    │ 1                    │ 3

  BOARD, BY STATUS                                                                               16 beans · 1 scrapped
  ████████████████████████████████████████████████████████████████████████████████████████████████████████████████████
  ████████████████████████████████████████████████████████████████████████████████████████████████████████████████████
  ■ in progress   ■ up next   ■ blocked   ■ draft   ■ done

  ┌ BOARD ──────────────────────────────────────────────────────────────────┐ ┌ AGENTS ──────────────────────────────┐
  │    BEAN       TITLE                PRIORITY  BLOCKED   PARENT    AGE    │ │ none yet · ⏎ on a bean starts one    │
  │  ■ IN PROGRESS  2                                                       │ └──────────────────────────────────────┘
  │ ▌◆ demo-m1a0  Milestone 1: read-…  high                           6d    │ ┌ EVENTS ──────────────────────────────┐
  │  ✦ demo-f3c0  Sections grouped b…  normal              ↑ m1a0     9h    │ │ quiet so far                         │
  │  ■ UP NEXT  9                                                           │ │                                      │
  │  ✖ demo-b4d0  Board flickers on …  critical            ↑ m1a0     7h    │ │                                      │
  │  • demo-t5e0  Snapshot tests at …  high                ↑ m1a0     1d    │ │                                      │
  │  • demo-t6f0  Narrow layout drop…  normal                         5d    │ │                                      │
  │  • demo-w3n0  Odd priority is ke…  someday                        9d    │ │                                      │
```

The layout switches at 80 columns, and the side panels appear at 110. Below
30 columns trellis shows "Widen the pane to 30 columns" instead of a broken
board.

## States

| State | Shows | Keys |
|---|---|---|
| Loading (first load) | `Loading beans from <dir>…` centred | `q` |
| Empty project | `No beans yet. Create one: beans create "Title" -t task` | `r`, `q` |
| Nothing up next | UP NEXT line `Nothing up next. z shows 50 done.` | all |
| Error, no board yet | red box: what failed and what to do (below) | `r` retry, `q` |
| Refresh failed, board kept | last good board; footer `refresh failed 12s ago: <reason> · r` | all |
| Bean blocked | card in BLOCKED with `⛓ <blocker>` | all |
| Agent blocked (slice 3) | card moves to NEEDS YOU with `⚑ permission` | `Enter` jumps |
| Dispatch result | footer notice for 6 s: started, jumped, refused (why), failed (why) | all |
| Outside Rex | board works; Enter says `Starting agents needs Rex` | all |
| Rex unreadable | last known agent slots kept; footer `agents unknown: <reason>` | all |

Error messages say what to do:

- `beans` not on PATH → `beans CLI not found on PATH. Install beans 0.4 or later, then press r.`
- no `.beans.yml` above the directory → `No beans project at <dir>. Run beans init there, or start trellis with a project path: trellis ~/src/my-project`
- `beans` exits non-zero → its first stderr line, then `Press r to retry.`
- output is not the expected JSON → `beans returned output trellis cannot read (beans <version>?). trellis expects beans 0.4.`

## Keys

| Key | Action | Slice |
|---|---|---|
| `↑`/`↓`, `k`/`j` | move selection | 1 |
| `g` / `G` | first / last card | 1 |
| `Ctrl-u` / `Ctrl-d`, `PgUp` / `PgDn` | half / full page | 1 |
| `Tab` / `Shift-Tab` | next / previous section | 1 |
| `z` | show or hide DONE | 1 |
| `r` | reload now | 1 |
| `?` | key help overlay | 1 |
| `q`, `Ctrl-c` | quit | 1 |
| `Enter` | dispatch agent work for the bean; again: jump to its Rex tab | 2 |
| `x` | mark for batch dispatch | later |
| `n` | select the next bean whose agent needs you and focus its tab | 3 |
| `Space` | detail drawer: body, checklist, blockers, diff, verdicts | 4 |
| `X` `X` | close the selected bean's agent or team | 4 |

Refresh: trellis polls the `.beans/` directory once a second (file count and
newest modification time) and reloads through `beans graphql` when it changes.
No file-watch dependency.

## Architecture

Three testable layers, plus a thin terminal loop:

1. **Source** (`source`): runs `beans graphql --json` and parses its output
   into `Bean` values. The parser is a pure function tested on recorded JSON;
   one contract test runs the real CLI against `tests/fixtures/sample`.
2. **Board model** (`board`): pure. Takes beans and `now`, produces sections
   and cards; owns selection and navigation. No terminal types.
3. **View** (`ui`): renders a board into a ratatui `Frame` at any width.
   Snapshot tests render into `TestBackend` at 40×24 and 120×30.
4. **App loop** (`main`): terminal setup and teardown, key events, refresh
   polling. Kept thin.

Later slices add `dispatch` (a `Dispatcher` trait with a fake and a
rex-team-backed implementation), `status` (OSC 7501 records per block) and
`usage` (openusage), each behind a trait so tests and demos run fakes.

## Slice plan

1. **Read-only board.** One project, sections, both layouts, states above,
   auto-refresh. Snapshot tests on a fixture project.
2. **Dispatch (fake agents).** `Enter` opens a Rex tab running the agent for
   the bean, without taking focus, labelled `trellis:<bean id>` (ADR 0003);
   `Enter` again focuses that tab. Done, draft and blocked beans, milestones
   and epics are refused with a footer message saying why. The card's agent
   slot shows `◌` while its tab is open. `scripts/fake-agent.sh` stands in for
   real agents and dispatch writes nothing to beans; real agents through
   `rex-team.sh`, with the bean marked in-progress, wait for the operator's go.
   Batch select (`x`) moves to a later slice.
3. **Live status.** Cards show agent state from OSC 7501, streamed from
   `rex events` (ADR 0005); beans whose agent is blocked or failed move to
   NEEDS YOU, with the agent's message on the card; `n` selects the next one
   and focuses its tab. The header shows `⟳ live` while checks succeed, the
   age in yellow once they stop. Proven with `scripts/demo-live.sh`, which
   drives the fake agent through working, blocked and done in a Rex split.
4. **Teams** (built, ADR 0007): `--team` starts an agent team through the Rex
   team lead, follows its worker across sessions, resumes after a startup
   dialog, and closes it with `X X`. Real dispatch waits for the Rust lead.
5. **Usage strip** (built, ADR 0008).
6. **Inbox and detail drawer.** Needs-you inbox view; drawer with body,
   checklist progress, blockers, diff and review verdicts. Input from the
   coding-policy session (rexmod, MIT, read not run): a "last turn" diff by
   snapshotting the worktree through a throwaway git index at dispatch and at
   stop; review notes per worktree sent with the agent's next message; agent
   Stop hooks as a done signal; open `file:line` in an editor pane. Its native
   side panel patches Rex.app: not that. Team-lead versions are tracked in
   gAmUssA/coding-policy#193; take them from the rex-team CLI rather than
   building a second copy.
7. **Several projects.** Project switcher, then a combined view.

Rex glue: `rex/trellis.lua` adds the `trellis_board` and `trellis_team` palette
actions, which open trellis in a split for the focused terminal's directory.
The operator loads it from `init.lua` by hand with the lines `trellis
rex-snippet` prints; trellis never edits Rex configuration.
