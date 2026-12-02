# TODO

## Milestone 0 - foundations
- [x] Design doc (docs/DESIGN.md), GitHub as the backend, no hosted server
- [x] ai-crew-sync review (docs/ai-crew-sync-review.md): optional add-on only
- [x] `orc env` hardware/software profile (crates/orc-env)
- [x] License: MIT
- [x] Published at github.com/openrecomp/open-recomp (moved from a personal account to the openrecomp org), labels created

## Milestone 1 - knowledge MVP
- [x] Findings format (Markdown + TOML front matter), load, search, scopes (crates/orc-kb)
- [x] Validator: schema, lifecycle, anti-spoofing (PR author = new entries' author),
      self-reproduction blocked, instruction-like text and secrets screening,
      needs-human rules for verified/retract/delete/non-kb files
- [x] `orc mcp` local stdio MCP server (15 tools incl. check_problem)
- [x] Attempts as GitHub issues with leases, labels, sub-issues, hardware summary
- [x] `check_problem`: similar open attempts, who, hardware vs mine, last progress
- [x] Claude Code hooks: session-start context, stop renews leases
- [x] Actions: ci (3 OSes), orc-automerge (pull_request_target, data-only), orc-sweep (hourly)
- [x] This repo is an open-recomp project (.orc/, kb/, AGENTS.md, .mcp.json, hooks)
- [x] Live test against GitHub (2026-11-27): open, sub-issue link, note, check_problem,
      renew, pause, close, finding PR + auto-merge, sweeper Action (remind, expire), close
      after grace, session-start hook; CI green on Linux, Windows, macOS
- [ ] Live test of a finding PR from a fork (needs a second account without push access)
- [x] Codex hooks and project MCP config (.codex/), agent + model recorded on attempts
- [x] Prebuilt `orc` release binaries (release workflow; scripts/install.sh, install.ps1)
- [x] Works with any MCP agent: context in MCP instructions, leases renewed by `orc mcp`;
      `orc init` writes config for OpenCode, Gemini CLI (hooks), Cursor and Copilot too
- [x] Quiet attempts: Claude Code's Stop hook asks once a day for progress or an outcome after 6h
      without activity; every agent's context carries the same reminder
- [x] Findings in open PRs show in search, context and check_problem as "pending" (orc sync fetches PR heads)

## Milestone 2 - trust and moderation
- [x] Roles: coordinators in policy, quarantine users/findings (kb/moderation.toml)
- [x] Suspect propagation through depends_on
- [x] Screening: `orc review` and review_* MCP tools for coordinators' own agents; advisory GitHub Models
      screen in auto-merge (can only hold a change for a human; fail-open)
- [x] Reputation (`orc reputation`), trust gate before auto-merge, per-change finding cap,
      per-person active attempt limit ([trust] and [attempts] in .orc/policy.toml)
- [x] Pins: findings name the files they're about (--pin / files), pinned to the commit; search,
      context, `orc recheck` and the dashboard flag them when that code changes
- [x] Smarter matching for check_problem and search: stemming, recomp synonyms, typo tolerance,
      IDF weighting (crates/orc-kb/src/text.rs); embeddings still possible later

## Milestone 3 - web front end
- [x] Live dashboard on GitHub Pages (web/: Vite + React + Tailwind + shadcn-style UI;
      `orc dashboard`, orc-dashboard workflow):
      activity feed, being-worked-on-now, games browser with search and console filter,
      game pages (attempts, findings, hardware matrix, activity), attempts, findings
- [x] Game catalog (kb/games/*.toml, `orc game add`, covers uploaded or https URL)
- [x] Per-platform support on games (works/partial/broken/planned; "Windows only" badges, Runs on
      filter) and applies-to OS/GPU on findings (shown everywhere; check_problem flags other setups)
- [x] Registry of other projects' knowledge repos (registry.toml)
- [x] Games as the home page: trending chart (rank, movement), all-games grid, filters
- [x] Add your game: issue form, agent prompt, approve-by-label Action; Unfiltered page
- [x] Contribute dialog per game; agent guides in docs/agents/
- [x] `orc init` writes AGENTS.md/CLAUDE.md, .mcp.json and hooks for forks
- [x] Faster rebuilds: workflows use the latest release binary when crates/ is unchanged (scripts/ci-orc.sh)
- [x] Finding details rendered as Markdown (no raw HTML, https links only, no images)
- [x] Review page: needs-human PRs, game requests, disputed/suspect findings, attempt limits,
      expired attempts, recent merges to revert, moderation, contributor reputation
- [x] Test requests: orc test request/list/report/close, MCP request_test/list_tests/report_test,
      results carry the tester's hardware; Tests page on the dashboard
- [x] Box art from libretro-thumbnails: `orc game covers`, auto-filled by `orc game add` and when a
      request without a cover is approved (linked, not copied); Decomp Buddy catalog pending their reply
- [x] Upload flow: covers limited to 1 MiB, bytes must match png/jpg/webp, maintainer approval,
      unreviewed covers hidden on Unfiltered until shown

## Milestone 4 - portability
- [x] Issue archive into git every 6 h (`orc archive`, archive workflow)
- [x] Mirror workflow (Codeberg, GitLab) and Radicle script; docs/RESILIENCE.md
- [x] Codeberg mirror live: https://codeberg.org/beuz/open-recomp
- [x] orc works with Forgejo/Codeberg (`host/owner/name` repos, `orc login`), tested end to end
      against a local Forgejo 11: attempts, findings as PRs incl. from forks, sweep, archive, dashboard
- [x] Forgejo Actions in .forgejo/workflows (off until ORC_PRIMARY=forgejo; not yet run on Codeberg)
- [x] Dashboard copy on Codeberg Pages via git-pages (dashboard workflow); needs the Codeberg token
      to include user: read (maintainer action)
- [x] `orc restore` recreates archived issues on a new tracker (tested onto a local Forgejo)
- [ ] (parked) Optional ai-crew-sync integration for teams that host a server
