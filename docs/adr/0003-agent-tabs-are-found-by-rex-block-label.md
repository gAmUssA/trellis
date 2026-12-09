# 0003 — Agent tabs are found by their Rex block label

- Status: accepted
- Date: 2026-12-08

## Context

Enter on a card starts agent work for that bean in a new Rex tab; Enter again
must jump to that tab, even after trellis restarts. trellis needs a record of
which tab works on which bean.

Options considered:

- **A state file** (bean id → block id) owned by trellis. Survives restarts,
  but it is a stateful artifact (schema, version, owner, migration), and it
  goes stale the moment a tab exits; every read would still have to be checked
  against Rex.
- **The Rex block label.** `rex run --label` sets a label that stays put when
  the program changes its terminal title, `session.list_blocks` returns it,
  and a tab whose program exits leaves the list by itself (checked on
  Rex 1.0.2-preview.1).

## Decision

- Each agent tab's block is labelled `trellis:<bean id>`; its window is
  labelled `<short id> <title>` for the tab header.
- The lookup is live: Enter lists the session's blocks, focuses a match, or
  opens a new tab (`rex run --focus=false`) when there is none. No file.
- Every program trellis launches runs under `env -u` for ANTHROPIC_API_KEY,
  OPENAI_API_KEY, XAI_API_KEY, GEMINI_API_KEY, GOOGLE_API_KEY and
  GOOGLE_AI_API_KEY, so agents use subscriptions.
- Enter refuses done, draft and blocked beans, and milestones and epics, unless
  an agent tab already exists for the bean (then it jumps).
- Until the operator approves real agents, the only program is
  `scripts/fake-agent.sh`, and dispatch writes nothing to beans. Marking a
  bean in-progress on dispatch arrives with real agents, through
  `beans update --if-match`.
- The bean id and title are passed as separate argv entries. Checked on
  Rex 1.0.2-preview.1: `rex run -- … printf '%s\n' "<title>"` printed a title
  holding `'`, `( )`, `;`, `$HOME`, a backtick and `"` verbatim, so the login
  shell does not re-parse arguments.
- Every rex call passes `--autostart=false`, a short `--timeout`, and
  `-s $REX_BLOCK`, so trellis acts on its own session and never starts a server.

## Consequences

- Easier: no state file to version or migrate; restarts and exited tabs need no
  cleanup; the operator can see the label in Rex.
- Harder: only tabs in trellis's own session are found; a tab moved to another
  session, or relabelled by hand, is no longer linked. Several projects
  (slice 6) must keep labels unique, which bean ids already are per project.
- Later work must honour: one label per bean, the key-stripping argv, and no
  bean writes from the fake agent path.
