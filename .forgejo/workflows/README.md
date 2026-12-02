# Forgejo Actions (for when the project lives on Codeberg)

These mirror the GitHub workflows for a full move to Codeberg/Forgejo. Every
job is off unless the repo variable `ORC_PRIMARY` is `forgejo`, so the
Codeberg mirror never runs them twice while GitHub is primary.

To switch on (see docs/RESILIENCE.md):

1. Codeberg repo, Settings: enable Actions (and request runners if needed).
2. Variables: `ORC_PRIMARY = forgejo`, `ORC_REPO = codeberg.org/<owner>/<repo>`,
   optionally `ORC_RUNNER` (default `codeberg-tiny`).
3. Secret `FORGEJO_TOKEN`: a token with repository and issue read/write and
   user read (for Pages), from an account with write access.

Status: written to match the GitHub workflows, not yet run on Codeberg.
