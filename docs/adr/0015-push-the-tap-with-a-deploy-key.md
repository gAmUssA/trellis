# 0015 — Push the tap with a deploy key

- Status: accepted
- Date: 2026-12-10

## Context

ADR 0011 had the release workflow push the formula to
`gAmUssA/homebrew-trellis` with a `HOMEBREW_TAP_TOKEN` secret, a fine-grained
personal token. GitHub offers no API to create one, so it could only be made
by hand in the browser, and it expires within a year. Options considered: that
token, a classic token (scoped to every repo the owner can write), a GitHub App
(an app to register and install for one push), and a write deploy key.

## Decision

- The tap carries a read-write deploy key, `trellis release bump-tap`.
- Its private half is the `HOMEBREW_TAP_DEPLOY_KEY` secret on
  `gAmUssA/trellis`, and the `bump-tap` job checks the tap out with it
  (`actions/checkout` `ssh-key`), so the push goes over SSH.
- Without the secret the job warns and the release stands, as before.

## Consequences

- The credential reaches one repo and does not expire; `gh repo deploy-key add`
  and `gh secret set` create or rotate it from the CLI.
- The key is tied to no person's account, so it outlives a token owner's access.
- Anyone who can edit the trellis workflows can push to the tap; that held for
  the token too.
