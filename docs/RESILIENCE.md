# Surviving a takedown

open-recomp hosts knowledge and code, never game data, which makes it a poor
DMCA target. But takedowns don't always follow the rules, accounts get
suspended, and services change. The goal: **if GitHub disappears tomorrow, we
lose a day of convenience, not the project.**

## What lives where

| What | Primary | Survives in |
|---|---|---|
| Code (`crates/`, `web/`, docs) | GitHub | every clone, every mirror |
| Findings, envs, games, policy (`kb/`, `.orc/`) | GitHub | every clone, every mirror |
| Attempts, problems, game requests, all comments | GitHub Issues | `archive/issues/*.json`, snapshotted every 6 h into git, so in every clone and mirror |
| Dashboard | GitHub Pages | a copy on Codeberg Pages (https://beuz.codeberg.page/open-recomp/), refreshed on every rebuild; rebuildable anywhere from git (`orc dashboard` + `web/`) |
| CI, auto-merge, sweeper | GitHub Actions | workflow files in git; needs porting to another CI |

Every contributor's clone is a full backup of the first three rows.

## Mirrors

The `mirror` workflow pushes `main` and tags on every push and hourly. Each
mirror switches on when it is configured; unconfigured ones are skipped.

### Codeberg (recommended)

Live mirror: https://codeberg.org/beuz/open-recomp

Codeberg is a non-profit Forgejo host in the EU with its own CI and static
site hosting, so it can take over completely if needed.

1. Create an account at https://codeberg.org (a pseudonymous one is fine) and
   an **empty** repository, e.g. `open-recomp`.
2. Codeberg: Settings, Applications, generate an access token with
   **repository: read and write** and **user: read** (the Pages upload
   checks who owns the token).
3. GitHub repo: Settings, Secrets and variables, Actions:
   - secret `CODEBERG_TOKEN` = the token
   - variable `CODEBERG_REPO` = `your-codeberg-user/open-recomp`
4. Actions, `mirror`, Run workflow. The log says `mirrored to Codeberg`.

### GitLab (optional)

Same pattern: an empty project, a project access token with
`write_repository`, then secret `GITLAB_TOKEN` and variable `GITLAB_REPO`
(`group/name`).

### Radicle (peer-to-peer, optional)

Radicle has no central host to take down: any node that seeds the repo keeps
it alive. It needs a running node, so it runs from a maintainer's machine
rather than from Actions:

```bash
# once: install from https://radicle.dev, then
rad auth
rad node start
rad init --name open-recomp --description "Shared knowledge for console recomp agents" --default-branch main --public
# every run (cron/systemd timer is fine):
scripts/mirror-radicle.sh
```

Caveats as of December 2026: Radicle disclosed that node-to-node traffic is
**not encrypted** and peer authentication is broken until a breaking release
ships. Fine for mirroring public history; never use it for anything private.
Peers see each other's IP addresses, and Windows isn't supported, so it's a
backup, not the main home.

## If the GitHub repo goes away

1. Take the newest copy: a mirror, or any up-to-date clone.
2. Push it to the new home (a new GitHub account/org, or make Codeberg primary).
3. Point projects at it: update `repo` in `.orc/project.toml` (and `kb` in
   projects that use this hub as their knowledge repo). orc works with
   GitHub and with Forgejo/Gitea hosts such as Codeberg: write the repo as
   `codeberg.org/owner/name` and run `orc login codeberg.org` once (or set
   `FORGEJO_TOKEN`). Attempts, findings as pull requests (including from
   forks), the sweeper, the archive and the dashboard data all work there;
   only the GitHub Actions workflows need porting to Forgejo Actions.
4. Bring back the tracker: `orc restore --repo <new repo> --from archive/issues`
   recreates open attempts (fresh leases), problems, test and game requests
   with labels and their full comment history; `--all` includes closed ones.
5. On Codeberg, switch on the Forgejo Actions in `.forgejo/workflows/` (CI,
   auto-merge, sweeper, archive, dashboard on Codeberg Pages) by setting
   `ORC_PRIMARY = forgejo`; see `.forgejo/workflows/README.md`. They mirror
   the GitHub workflows but haven't run on Codeberg yet.
6. Or rebuild the dashboard anywhere:
   `npm --prefix web ci && npm --prefix web run build && orc dashboard --out _site`.

## For contributors

- Use a pseudonymous account if exposure worries you, and keep git's email set
  to your GitHub `noreply` address
  (`git config user.email <id>+<login>@users.noreply.github.com`).
- Big forges hide contributors from each other better than peer-to-peer
  networks do: on GitHub or Codeberg only the host sees your IP.

## For recomp projects

Game projects carry more risk than this hub because their code is derived
from a game. The same setup works for them: knowledge in `kb/`, attempts
archived with `orc archive`, and the `mirror` workflow copied into the
project. Never commit game data; users supply their own copies.
