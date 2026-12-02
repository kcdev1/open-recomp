mod agentfiles;
mod archive;
mod attempts;
mod catchup;
mod check;
mod context;
mod covers;
mod dashboard;
mod forge;
mod hooks;
mod mcp;
mod pending;
mod project;
mod publish;
mod recheck;
mod requests;
mod restore;
mod review;
mod state;
mod testreq;

use anyhow::{bail, Context, Result};
use attempts::{OpenArgs, Outcome};
use clap::{Parser, Subcommand};
use orc_env::Environment;
use orc_kb::search::{search, Query};
use orc_kb::validate::{check, check_change};
use orc_kb::{Evidence, FsSource, GitSource, Kb, Kind, Project, ReproResult, Status};
use project::Ctx;
use std::path::PathBuf;

/// open-recomp: shared knowledge and attempts for recompilation projects.
#[derive(Parser)]
#[command(name = "orc", version)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Print this machine's hardware/software profile (coarse, no identifiers).
    Env {
        #[arg(long)]
        json: bool,
    },
    /// Set up .orc/ in the current repo and create the GitHub labels.
    Init {
        #[arg(long)]
        name: String,
        /// GitHub owner/name of the knowledge repo, or "self".
        #[arg(long, default_value = "self")]
        kb: String,
        #[arg(long)]
        scope: String,
        /// GitHub owner/name of this repo.
        #[arg(long)]
        repo: Option<String>,
        /// Your GitHub login, listed as the first coordinator.
        #[arg(long)]
        coordinator: Option<String>,
        /// Don't write AGENTS.md, CLAUDE.md, .mcp.json and Claude Code hooks.
        #[arg(long)]
        no_agent_files: bool,
        /// gh account orc acts as in this checkout (see `orc account`).
        #[arg(long)]
        github_account: Option<String>,
    },
    /// Refresh orc's clone of the knowledge repo.
    Sync,
    /// Search findings.
    Search {
        query: Vec<String>,
        #[arg(long)]
        scope: Option<String>,
        #[arg(long, value_delimiter = ',')]
        status: Vec<String>,
        #[arg(long, default_value_t = 20)]
        limit: usize,
    },
    /// Show one finding.
    Show { id: String },
    /// Context an agent gets at session start.
    Context {
        #[arg(long)]
        scope: Option<String>,
    },
    /// Who is already working on a problem like this one?
    Check {
        description: Vec<String>,
        #[arg(long)]
        scope: Option<String>,
    },
    /// Write findings.
    #[command(subcommand)]
    Finding(FindingCmd),
    /// Attempts (GitHub issues).
    #[command(subcommand)]
    Attempt(AttemptCmd),
    /// Game catalog.
    #[command(subcommand)]
    Game(GameCmd),
    /// Maintainer queue: knowledge PRs waiting for a human.
    #[command(subcommand)]
    Review(ReviewCmd),
    /// Advisory AI screen of a change's findings (run in CI with GitHub Models).
    Screen {
        #[arg(long)]
        base: String,
        #[arg(long)]
        head: String,
        /// Repo checkout holding both revisions (default: current directory).
        #[arg(long)]
        root: Option<PathBuf>,
        #[arg(long, default_value = "openai/gpt-4.1-mini")]
        model: String,
        /// OpenAI-compatible chat completions URL (default: GitHub Models; key from ORC_SCREEN_KEY).
        #[arg(long)]
        url: Option<String>,
    },
    /// Test requests: ask people with specific hardware to try something.
    #[command(subcommand)]
    Test(TestCmd),
    /// Build the dashboard data (data.json) and site.
    Dashboard {
        /// Output directory.
        #[arg(long, default_value = "_site")]
        out: PathBuf,
        /// Built dashboard site (`npm run build` in web/).
        #[arg(long, default_value = "web/dist")]
        site: PathBuf,
        /// Knowledge repo root (default: current directory).
        #[arg(long)]
        root: Option<PathBuf>,
        /// GitHub owner/name for attempts and links (default: from .orc/project.toml).
        #[arg(long)]
        repo: Option<String>,
        /// Skip GitHub (no attempts, no registry), for local previews.
        #[arg(long)]
        offline: bool,
    },
    /// Validate the knowledge base, or a change to it (CI).
    Validate {
        /// Directory to validate (default: the current directory).
        #[arg(long)]
        root: Option<PathBuf>,
        /// Base git revision; with --head, validates the change between them.
        #[arg(long, requires = "head")]
        base: Option<String>,
        #[arg(long)]
        head: Option<String>,
        /// GitHub login that opened the pull request.
        #[arg(long)]
        pr_author: Option<String>,
        /// Exit 3 unless the change is safe to merge without a human.
        #[arg(long)]
        require_auto: bool,
        #[arg(long)]
        json: bool,
    },
    /// Remind, expire and close attempts, and re-run auto-merge for knowledge
    /// PRs it missed (run by the scheduled Action).
    Sweep {
        #[arg(long)]
        repo: String,
        /// Directory with .orc/policy.toml (default: current directory).
        #[arg(long)]
        root: Option<PathBuf>,
        #[arg(long)]
        dry_run: bool,
    },
    /// Show or set which GitHub account orc acts as in this checkout
    /// (attempts, findings, comments). Stored in .orc/local.toml, never
    /// committed. Without it, orc uses gh's active login.
    Account {
        /// gh login to use here (it must be signed in with `gh auth login`).
        login: Option<String>,
        /// Go back to gh's active login.
        #[arg(long, conflicts_with = "login")]
        clear: bool,
    },
    /// Save a Forgejo/Codeberg access token for HOST (read from stdin).
    /// GitHub uses `gh auth login` instead.
    Login { host: String },
    /// Findings whose pinned code changed in this checkout since they were observed.
    Recheck,
    /// Reputation of everyone (or one login) in the knowledge base.
    Reputation { login: Option<String> },
    /// Recreate archived issues (archive/issues) on a new tracker after a takedown or a move.
    Restore {
        /// Target repo (owner/name or host/owner/name).
        #[arg(long)]
        repo: String,
        /// Archive directory.
        #[arg(long, default_value = "archive/issues")]
        from: PathBuf,
        /// Also recreate closed issues (closed again after creation).
        #[arg(long)]
        all: bool,
        #[arg(long)]
        dry_run: bool,
    },
    /// Snapshot GitHub issues and comments into archive/ (run by a scheduled Action).
    Archive {
        #[arg(long)]
        repo: String,
        /// Repo root to write into (default: current directory).
        #[arg(long)]
        root: Option<PathBuf>,
    },
    /// Local MCP server over stdio.
    Mcp,
    /// Claude Code hooks.
    #[command(subcommand)]
    Hook(HookCmd),
}

// Parsed once at startup; variant size does not matter.
#[allow(clippy::large_enum_variant)]
#[derive(Subcommand)]
enum FindingCmd {
    /// Propose a new finding.
    New {
        #[arg(long)]
        scope: Option<String>,
        #[arg(long)]
        subject: String,
        #[arg(long)]
        kind: Kind,
        #[arg(long)]
        claim: String,
        #[arg(long, default_value = "")]
        details: String,
        /// type:ref, e.g. commit:repo@abc123 (repeatable)
        #[arg(long)]
        evidence: Vec<String>,
        #[arg(long)]
        depends_on: Vec<String>,
        #[arg(long)]
        attempt: Option<u64>,
        /// Agent that produced it (claude-code, codex, ...).
        #[arg(long, default_value = "orc-cli")]
        agent: String,
        /// Model id, if an agent produced it.
        #[arg(long)]
        model: Option<String>,
        /// File the finding is about (repeatable); pinned to the current commit
        /// so the finding gets flagged when the file changes.
        #[arg(long = "pin")]
        files: Vec<String>,
        /// Only applies on this OS (repeatable): windows, linux, macos, android.
        #[arg(long = "os")]
        only_os: Vec<String>,
        /// Only applies with this GPU vendor (repeatable): nvidia, amd, intel, apple, ...
        #[arg(long = "gpu")]
        only_gpu: Vec<String>,
    },
    /// Record a reproduction of someone else's finding.
    Reproduce {
        id: String,
        #[arg(long)]
        failed: bool,
        #[arg(long)]
        notes: Option<String>,
        #[arg(long)]
        evidence: Vec<String>,
    },
    /// Dispute a finding.
    Dispute {
        id: String,
        #[arg(long)]
        reason: String,
        #[arg(long)]
        evidence: Vec<String>,
    },
    /// Retract your own finding.
    Retract {
        id: String,
        #[arg(long)]
        reason: String,
    },
}

#[derive(Subcommand)]
enum AttemptCmd {
    Open {
        #[arg(long)]
        scope: Option<String>,
        #[arg(long)]
        problem: String,
        #[arg(long)]
        hypothesis: String,
        #[arg(long)]
        approach: String,
        #[arg(long)]
        problem_issue: Option<u64>,
        #[arg(long)]
        lease_hours: Option<u32>,
        /// Coding agent doing the work (default: detected by the session hook).
        #[arg(long)]
        agent: Option<String>,
        /// Model doing the work (default: detected by the session hook).
        #[arg(long)]
        model: Option<String>,
    },
    List,
    Renew {
        number: u64,
        #[arg(long)]
        hours: Option<u32>,
    },
    Pause {
        number: u64,
    },
    Note {
        number: u64,
        text: Vec<String>,
    },
    Close {
        number: u64,
        #[arg(long, value_enum)]
        outcome: Outcome,
        #[arg(long)]
        summary: String,
        #[arg(long)]
        finding: Vec<String>,
    },
}

// Parsed once at startup; variant size does not matter.
#[allow(clippy::large_enum_variant)]
#[derive(Subcommand)]
enum GameCmd {
    /// Add or update a game (opens a pull request; a maintainer merges it).
    Add {
        #[arg(long)]
        platform: String,
        /// Title id or serial.
        #[arg(long)]
        id: String,
        /// The original game's name.
        #[arg(long)]
        name: String,
        /// The recomp project's own name, if any.
        #[arg(long)]
        title: Option<String>,
        /// PC platform the recomp runs on (repeatable): windows, linux, macos, android, web.
        #[arg(long = "target")]
        targets: Vec<String>,
        #[arg(long, default_value = "planned")]
        status: orc_kb::GameStatus,
        #[arg(long)]
        region: Option<String>,
        #[arg(long)]
        year: Option<u16>,
        /// Recomp repo owner/name (repeatable).
        #[arg(long = "repo")]
        repos: Vec<String>,
        /// Cover image URL (https).
        #[arg(long, conflicts_with = "cover_file")]
        cover: Option<String>,
        /// Local cover image to upload (png/jpg/webp, max 1 MiB).
        #[arg(long)]
        cover_file: Option<PathBuf>,
        /// Don't look up box art on libretro-thumbnails when no cover is given.
        #[arg(long)]
        no_cover_lookup: bool,
        /// Current state on a platform, repeatable: windows=works, linux=partial, macos=planned
        /// (works, partial, broken, planned). --target X is the same as X=works.
        #[arg(long = "support")]
        support: Vec<String>,
        #[arg(long = "tag")]
        tags: Vec<String>,
        #[arg(long)]
        description: Option<String>,
    },
    List,
    /// Search libretro-thumbnails for box art.
    Covers {
        #[arg(long)]
        platform: String,
        name: Vec<String>,
    },
    /// Turn an approved "Add a game" issue into a catalog entry (used by the Action).
    FromIssue {
        #[arg(long)]
        repo: String,
        #[arg(long)]
        number: u64,
        /// Write kb/games/<file> under --root (default: only print it).
        #[arg(long)]
        write: bool,
        #[arg(long)]
        root: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
enum ReviewCmd {
    /// PRs waiting for a maintainer, with their findings.
    List,
    /// A PR's findings in full plus the validator's report.
    Show { number: u64 },
    /// Merge it (coordinators only).
    Approve {
        number: u64,
        #[arg(long)]
        comment: Option<String>,
    },
    /// Close it with a reason (coordinators only).
    Reject {
        number: u64,
        #[arg(long)]
        reason: String,
    },
}

#[derive(Subcommand)]
enum TestCmd {
    /// Ask for a test.
    Request {
        #[arg(long)]
        scope: Option<String>,
        /// One line: what should be tested.
        #[arg(long)]
        what: String,
        #[arg(long)]
        steps: String,
        #[arg(long)]
        expect: String,
        /// Wanted GPU vendor (repeatable): nvidia, amd, intel, apple, ...
        #[arg(long = "gpu")]
        gpu_vendors: Vec<String>,
        /// Wanted OS (repeatable): windows, linux, macos.
        #[arg(long = "os")]
        os: Vec<String>,
        #[arg(long)]
        finding: Option<String>,
        #[arg(long)]
        attempt: Option<u64>,
        /// Commit, branch or release to test.
        #[arg(long)]
        build: Option<String>,
    },
    /// Open test requests, marking the ones that fit this machine.
    List,
    /// Report a result (your hardware profile is attached).
    Report {
        number: u64,
        #[arg(long, value_enum)]
        result: TestResultArg,
        #[arg(long, default_value = "")]
        notes: String,
    },
    /// Close your own test request.
    Close {
        number: u64,
        #[arg(long)]
        summary: String,
    },
}

#[derive(Clone, Copy, clap::ValueEnum)]
enum TestResultArg {
    Pass,
    Fail,
    Partial,
}

#[derive(Subcommand)]
enum HookCmd {
    /// Inject shared context (Claude Code and Codex SessionStart).
    SessionStart {
        /// Agent name if it can't be detected (claude-code, codex, ...).
        #[arg(long)]
        agent: Option<String>,
        /// Trim the injected context to this many characters (Codex default limit: 2500).
        #[arg(long)]
        max_chars: Option<usize>,
    },
    /// Renew leases of attempts this machine works on (Stop hook).
    Stop {
        #[arg(long)]
        agent: Option<String>,
    },
}

fn main() {
    if let Err(e) = run(Cli::parse()) {
        eprintln!("orc: {e:#}");
        std::process::exit(1);
    }
}

fn ctx() -> Result<Ctx> {
    Ctx::discover(&std::env::current_dir()?)
}

fn parse_evidence(items: &[String]) -> Result<Vec<Evidence>> {
    items
        .iter()
        .map(|e| {
            let (t, r) = e.split_once(':').with_context(|| format!("evidence {e:?} must be type:ref"))?;
            Ok(Evidence { kind: t.parse().map_err(anyhow::Error::msg)?, reference: r.to_string() })
        })
        .collect()
}

fn print_published(p: &publish::Published) {
    println!("{} ({}) -> {}", p.id, p.status, p.location);
    for n in &p.needs_human {
        println!("  needs a human: {n}");
    }
}

fn run(cli: Cli) -> Result<()> {
    match cli.cmd {
        Cmd::Env { json } => {
            let env = Environment::collect();
            if json {
                let out = serde_json::json!({ "id": env.fingerprint(), "env": env });
                println!("{}", serde_json::to_string_pretty(&out)?);
            } else {
                println!("{}  [{}]", env.summary(), env.fingerprint());
            }
        }
        Cmd::Init { name, kb, scope, repo, coordinator, no_agent_files, github_account } => {
            if let Some(a) = &github_account {
                set_account(&std::env::current_dir()?, Some(a))?;
            } else {
                project::apply_local(&std::env::current_dir()?)?;
            }
            init(name, kb, scope, repo, coordinator)?;
            if !no_agent_files {
                agentfiles::write(&std::env::current_dir()?)?;
                print_restart_notice();
            }
        }
        Cmd::Sync => {
            let c = ctx()?;
            c.sync(true)?;
            println!("knowledge base at {}", c.kb_root().display());
        }
        Cmd::Search { query, scope, status, limit } => {
            let c = ctx()?;
            let kb = c.kb()?;
            let statuses = status
                .iter()
                .map(|s| {
                    serde_json::from_value::<Status>(serde_json::json!(s))
                        .map_err(|_| anyhow::anyhow!("unknown status {s}"))
                })
                .collect::<Result<Vec<_>>>()?;
            let text = query.join(" ");
            let hits = search(&kb, &Query { text: text.clone(), scope: scope.clone(), statuses, limit });
            let stale = c.stale(hits.iter().map(|h| h.finding));
            print!("{}", recheck::annotate(&context::hits_text(&hits), &stale));
            let pend = c.pending();
            print!("{}", pending::text(&pending::matching(&pend, &text, scope.as_deref())));
        }
        Cmd::Show { id } => {
            let kb = ctx()?.kb()?;
            let f = kb.get(&id).with_context(|| format!("no finding {id}"))?;
            print!("{}", f.render());
        }
        Cmd::Context { scope } => {
            let c = ctx()?;
            let kb = c.kb()?;
            let attempts = c.repo().ok().and_then(|r| attempts::list(r).ok());
            let me = publish::login(&c).ok();
            let scope = scope.unwrap_or_else(|| c.project.default_scope.clone());
            print!("{}", context::for_scope(&kb, &scope, attempts.as_deref(), me.as_deref()));
        }
        Cmd::Check { description, scope } => {
            print!("{}", check::check(&ctx()?, &description.join(" "), scope.as_deref())?);
        }
        Cmd::Finding(f) => finding(f)?,
        Cmd::Attempt(a) => attempt(a)?,
        Cmd::Game(g) => game(g)?,
        Cmd::Test(t) => test_cmd(t)?,
        Cmd::Review(r) => {
            let c = ctx()?;
            match r {
                ReviewCmd::List => {
                    c.sync(true)?;
                    let (repo, clone) = match &c.mode {
                        project::Mode::GitHub { repo, clone } => (repo.clone(), clone.clone()),
                        project::Mode::Local { .. } => bail!("review needs the project's forge repo"),
                    };
                    print!("{}", review::list_text(&repo, &clone)?);
                }
                ReviewCmd::Show { number } => print!("{}", review::show(&c, number)?),
                ReviewCmd::Approve { number, comment } => {
                    review::approve(&c, number, comment.as_deref())?;
                    println!("PR #{number} merged");
                }
                ReviewCmd::Reject { number, reason } => {
                    review::reject(&c, number, &reason)?;
                    println!("PR #{number} closed");
                }
            }
        }
        Cmd::Screen { base, head, root, model, url } => {
            let url = url.filter(|u| !u.trim().is_empty()).unwrap_or_else(|| review::DEFAULT_SCREEN_URL.to_string());
            let root = root.unwrap_or(std::env::current_dir()?);
            let findings = review::changed_findings(&root, &base, &head)?;
            match review::screen(&findings, &url, &model, &review::token_from_env()?) {
                review::Verdict::Ok => println!("screen: ok ({} finding(s))", findings.len()),
                review::Verdict::Skipped(why) => println!("screen skipped, changes nothing: {why}"),
                review::Verdict::Flag(reasons) => {
                    println!("screen: flagged for a human");
                    for r in reasons {
                        println!("- {r}");
                    }
                    std::process::exit(3);
                }
            }
        }
        Cmd::Dashboard { out, site, root, repo, offline } => {
            let root = root.unwrap_or(std::env::current_dir()?);
            let repo = match repo {
                Some(r) => Some(r),
                None => Ctx::discover(&root).ok().and_then(|c| c.project.kb_repo().map(String::from)),
            };
            dashboard::build(&root, repo.as_deref(), &site, &out, offline)?;
            println!("dashboard written to {}", out.display());
        }
        Cmd::Validate { root, base, head, pr_author, require_auto, json } => {
            let root = root.unwrap_or(std::env::current_dir()?);
            let report = match (&base, &head) {
                (Some(b), Some(h)) => {
                    // Compare against where the change branched off, so findings merged to the
                    // base branch afterwards don't look deleted.
                    let mb = project::git(Some(&root), &["merge-base", b, h])?;
                    let base_kb = Kb::load(&GitSource::new(&root, mb.trim()).map_err(anyhow::Error::msg)?);
                    let head_kb = Kb::load(&GitSource::new(&root, h).map_err(anyhow::Error::msg)?);
                    let range = format!("{b}...{h}");
                    let diff = project::git(Some(&root), &["diff", "--name-only", "--no-renames", &range])?;
                    let paths: Vec<String> = diff.lines().map(String::from).collect();
                    check_change(&base_kb, &head_kb, pr_author.as_deref(), &paths)
                }
                _ => check(&Kb::load(&FsSource::new(&root))),
            };
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                for e in &report.errors {
                    println!("error: {e}");
                }
                for n in &report.needs_human {
                    println!("needs a human: {n}");
                }
                if report.auto_mergeable() {
                    println!("ok");
                }
            }
            if !report.ok() {
                std::process::exit(2);
            }
            if require_auto && !report.auto_mergeable() {
                std::process::exit(3);
            }
        }
        Cmd::Sweep { repo, root, dry_run } => {
            forge::check_repo(&repo)?;
            let root = root.unwrap_or(std::env::current_dir()?);
            let policy = Kb::load(&FsSource::new(root)).policy;
            for line in attempts::sweep(&repo, &policy, dry_run)? {
                println!("{line}");
            }
            // A failure here shouldn't stop the attempt sweep, which already ran.
            match catchup::run(&repo, dry_run, chrono::Utc::now()) {
                Ok(lines) => lines.iter().for_each(|l| println!("{l}")),
                Err(e) => eprintln!("could not check for missed auto-merge runs: {e}"),
            }
        }
        Cmd::Account { login, clear } => {
            let cwd = std::env::current_dir()?;
            let dir = project::find_dir(&cwd).unwrap_or(cwd);
            if clear {
                set_account(&dir, None)?;
                println!("orc now uses gh's active login here");
            } else if let Some(l) = login {
                set_account(&dir, Some(&l))?;
            } else {
                project::apply_local(&dir)?;
                let who = forge::viewer(forge::GITHUB)?;
                match forge::account() {
                    Some(_) => println!("orc acts as @{who} here (set in {})", project::LOCAL_FILE),
                    None => println!("orc acts as @{who} here (gh's active login)"),
                }
            }
        }
        Cmd::Login { host } => {
            use std::io::{BufRead, IsTerminal};
            if host == forge::GITHUB {
                bail!("for GitHub, run `gh auth login`");
            }
            forge::check_repo(&format!("{host}/x/y"))?;
            if std::io::stdin().is_terminal() {
                eprintln!(
                    "Create a token at https://{host}/user/settings/applications with repository and issue read/write,"
                );
                eprintln!("then paste it here and press Enter:");
            }
            let mut token = String::new();
            std::io::stdin().lock().read_line(&mut token)?;
            let token = token.trim();
            if token.is_empty() || token.contains(char::is_whitespace) {
                bail!("no token given");
            }
            let path = forge::save_token(&host, token)?;
            match forge::viewer(&format!("{host}/x/y")) {
                Ok(who) => println!("logged in to {host} as {who} (token saved in {})", path.display()),
                Err(e) => println!("saved, but {host} rejected it: {e}"),
            }
        }
        Cmd::Recheck => {
            let c = ctx()?;
            let kb = c.kb()?;
            let stale = c.stale(kb.visible());
            if stale.is_empty() {
                println!("no pinned findings have changed code here");
            }
            for (id, files) in &stale {
                let f = kb.get(id).expect("from kb");
                println!("{id} [{}] {}: {}\n    changed: {}", f.status, f.scope, f.subject, files.join(", "));
            }
        }
        Cmd::Reputation { login } => {
            let kb = ctx()?.kb()?;
            let mut people: Vec<_> = orc_kb::reputation::reputation(&kb).into_values().collect();
            people.sort_by(|a, b| b.score.cmp(&a.score).then(a.login.cmp(&b.login)));
            println!(
                "{:<24} {:>5} {:>8} {:>8} {:>7} {:>8}  trusted",
                "login", "score", "findings", "verified", "reviews", "disputed"
            );
            let t = &kb.policy.trust;
            for r in people.iter().filter(|r| login.as_deref().is_none_or(|l| l.eq_ignore_ascii_case(&r.login))) {
                let trusted = kb.policy.is_coordinator(&r.login)
                    || (!r.quarantined && r.contributions() >= t.auto_merge_after && r.score >= t.min_reputation);
                println!(
                    "{:<24} {:>5} {:>8} {:>8} {:>7} {:>8}  {}{}",
                    r.login,
                    r.score,
                    r.findings,
                    r.verified,
                    r.reviews_given,
                    r.disputed,
                    if trusted { "yes" } else { "no" },
                    if r.quarantined { " (quarantined)" } else { "" }
                );
            }
        }
        Cmd::Restore { repo, from, all, dry_run } => {
            let hours = Kb::load(&FsSource::new(std::env::current_dir()?)).policy.attempts.lease_default_hours;
            for line in restore::run(&from, &repo, all, dry_run, hours)? {
                println!("{line}");
            }
        }
        Cmd::Archive { repo, root } => {
            let root = root.unwrap_or(std::env::current_dir()?);
            let (n, changed) = archive::run(&repo, &root)?;
            println!("archived {n} issues, {changed} file(s) changed");
        }
        Cmd::Mcp => mcp::serve()?,
        Cmd::Hook(HookCmd::SessionStart { agent, max_chars }) => hooks::session_start(agent, max_chars),
        Cmd::Hook(HookCmd::Stop { agent }) => hooks::stop(agent),
    }
    Ok(())
}

fn finding(cmd: FindingCmd) -> Result<()> {
    let c = ctx()?;
    let p = match cmd {
        FindingCmd::New {
            scope,
            subject,
            kind,
            claim,
            details,
            evidence,
            depends_on,
            attempt,
            agent,
            model,
            files,
            only_os,
            only_gpu,
        } => publish::propose(
            &c,
            publish::NewFinding {
                scope: scope.unwrap_or_else(|| c.project.default_scope.clone()),
                subject,
                kind,
                claim,
                body: details,
                evidence: parse_evidence(&evidence)?,
                depends_on,
                attempt,
                agent: Some(agent),
                model,
                files,
                applies_to: orc_kb::AppliesTo {
                    os: only_os.iter().map(|x| x.to_ascii_lowercase()).collect(),
                    gpu: only_gpu.iter().map(|x| x.to_ascii_lowercase()).collect(),
                },
            },
        )?,
        FindingCmd::Reproduce { id, failed, notes, evidence } => {
            let r = if failed { ReproResult::NotReproduced } else { ReproResult::Reproduced };
            publish::reproduce(&c, &id, r, notes, parse_evidence(&evidence)?)?
        }
        FindingCmd::Dispute { id, reason, evidence } => publish::dispute(&c, &id, reason, parse_evidence(&evidence)?)?,
        FindingCmd::Retract { id, reason } => publish::retract(&c, &id, reason)?,
    };
    print_published(&p);
    Ok(())
}

fn attempt(cmd: AttemptCmd) -> Result<()> {
    let c = ctx()?;
    let repo = c.repo()?.to_string();
    let policy = || c.kb().map(|kb| kb.policy);
    match cmd {
        AttemptCmd::Open { scope, problem, hypothesis, approach, problem_issue, lease_hours, agent, model } => {
            let env = Environment::collect();
            let (s_agent, s_model) = hooks::current_session();
            let scope = scope.unwrap_or_else(|| c.project.default_scope.clone());
            let a = attempts::open(
                &repo,
                &policy()?,
                OpenArgs {
                    scope: &scope,
                    problem: &problem,
                    hypothesis: &hypothesis,
                    approach: &approach,
                    problem_issue,
                    lease_hours,
                    env: Some(&env),
                    agent: agent.or(s_agent),
                    model: model.or(s_model),
                },
            )?;
            println!("#{} {} (lease until {})", a.number, a.url, a.meta.lease_expires);
        }
        AttemptCmd::List => {
            let all = attempts::list(&repo)?;
            let refs: Vec<&attempts::Attempt> = all.iter().collect();
            print!("{}", if refs.is_empty() { "No open attempts.\n".into() } else { context::attempts_text(&refs) });
        }
        AttemptCmd::Renew { number, hours } => {
            let m = attempts::renew(&repo, number, &policy()?, hours)?;
            println!("#{number} lease until {}", m.lease_expires);
        }
        AttemptCmd::Pause { number } => {
            let m = attempts::pause(&repo, number, &policy()?)?;
            println!("#{number} paused until {}", m.lease_expires);
        }
        AttemptCmd::Note { number, text } => println!("{}", attempts::note(&repo, number, &text.join(" "))?),
        AttemptCmd::Close { number, outcome, summary, finding } => {
            attempts::close(&repo, number, &policy()?, outcome, &summary, &finding)?;
            println!("#{number} closed");
        }
    }
    Ok(())
}

fn test_cmd(cmd: TestCmd) -> Result<()> {
    let c = ctx()?;
    let repo = c.repo()?.to_string();
    match cmd {
        TestCmd::Request { scope, what, steps, expect, gpu_vendors, os, finding, attempt, build } => {
            let scope = scope.unwrap_or_else(|| c.project.default_scope.clone());
            let t = testreq::request(
                &repo,
                testreq::RequestArgs {
                    scope: &scope,
                    what: &what,
                    steps: &steps,
                    expect: &expect,
                    gpu_vendors,
                    os,
                    finding,
                    attempt,
                    build,
                },
            )?;
            println!("#{} {} (wants {})", t.number, t.url, t.meta.wants.label());
        }
        TestCmd::List => {
            let mine = attempts::Hw::from_env(&Environment::collect());
            print!("{}", testreq::list_text(&testreq::list(&repo)?, &mine));
        }
        TestCmd::Report { number, result, notes } => {
            let outcome = match result {
                TestResultArg::Pass => testreq::Outcome::Pass,
                TestResultArg::Fail => testreq::Outcome::Fail,
                TestResultArg::Partial => testreq::Outcome::Partial,
            };
            println!("{}", testreq::report(&repo, number, outcome, &notes, &Environment::collect())?);
        }
        TestCmd::Close { number, summary } => {
            testreq::close(&repo, number, &summary)?;
            println!("#{number} closed");
        }
    }
    Ok(())
}

fn game(cmd: GameCmd) -> Result<()> {
    if let GameCmd::FromIssue { repo, number, write, root } = cmd {
        forge::check_repo(&repo)?;
        let v = forge::api("GET", &format!("repos/{repo}/issues/{number}"), None)?;
        let labeled = v["labels"].as_array().into_iter().flatten().any(|l| l["name"] == requests::LABEL_REQUEST);
        if !labeled {
            bail!("#{number} is not labeled {}", requests::LABEL_REQUEST);
        }
        let fields = requests::parse_form(v["body"].as_str().unwrap_or_default());
        let mut g = requests::game_from_form(&fields)
            .map_err(|e| anyhow::anyhow!("#{number} is not a valid game:\n- {}", e.join("\n- ")))?;
        if g.cover.is_none() {
            if let Some(c) = covers::best(&g.platform, &g.name) {
                println!("box art from libretro-thumbnails: {}", c.name);
                g.cover = Some(c.url);
            }
        }
        let root = root.unwrap_or(std::env::current_dir()?);
        let path = root.join(g.path());
        println!("{} ({}, {})", g.title.clone().unwrap_or_else(|| g.name.clone()), g.platform, g.id);
        if path.exists() {
            bail!("{} is already in the catalog", g.path());
        }
        if write {
            std::fs::create_dir_all(path.parent().expect("has parent"))?;
            std::fs::write(&path, g.render())?;
            println!("wrote {}", g.path());
        } else {
            print!("{}", g.render());
        }
        return Ok(());
    }
    if let GameCmd::Covers { platform, name } = &cmd {
        let found = covers::search(platform, &name.join(" "))?;
        if found.is_empty() {
            println!("no matches");
        }
        for c in found {
            println!("{:.2}  {}\n      {}", c.score, c.name, c.url);
        }
        return Ok(());
    }
    let c = ctx()?;
    match cmd {
        GameCmd::Add {
            platform,
            id,
            name,
            title,
            targets,
            status,
            region,
            year,
            repos,
            mut cover,
            cover_file,
            no_cover_lookup,
            support,
            tags,
            description,
        } => {
            let support = support
                .iter()
                .map(|kv| {
                    let (k, v) =
                        kv.split_once('=').with_context(|| format!("--support {kv:?} must be platform=state"))?;
                    Ok((
                        k.trim().to_ascii_lowercase(),
                        v.trim().parse::<orc_kb::Support>().map_err(anyhow::Error::msg)?,
                    ))
                })
                .collect::<Result<std::collections::BTreeMap<_, _>>>()?;
            if cover.is_none() && cover_file.is_none() && !no_cover_lookup {
                match covers::best(&platform, &name) {
                    Some(c) => {
                        println!("using box art: {} ({})", c.name, c.url);
                        cover = Some(c.url);
                    }
                    None => println!(
                        "no exact box art match; run `orc game covers --platform {platform} {name}` to pick one"
                    ),
                }
            }
            let g = orc_kb::Game {
                name,
                title,
                platform,
                id,
                status,
                region,
                year,
                repos,
                cover,
                targets,
                tags,
                description,
                support,
            };
            let (location, needs_human) = publish::save_game(&c, g, cover_file.as_deref())?;
            println!("{location}");
            for n in needs_human {
                println!("  needs a human: {n}");
            }
        }
        GameCmd::FromIssue { .. } => unreachable!("handled above"),
        GameCmd::Covers { .. } => unreachable!("handled above"),
        GameCmd::List => {
            let kb = c.kb()?;
            if kb.games.is_empty() {
                println!("No games yet.");
            }
            for (_, g) in kb.games.values() {
                let status = serde_json::to_value(g.status)?.as_str().unwrap_or_default().to_string();
                println!("{:<8} {:<14} {:<12} {}", g.platform, g.id, status, g.name);
            }
        }
    }
    Ok(())
}

/// Save (or clear) the account in .orc/local.toml after checking gh can act as it.
fn set_account(dir: &std::path::Path, login: Option<&str>) -> Result<()> {
    let mut local = project::Local::load(dir)?;
    match login {
        Some(l) => {
            let l = l.trim().trim_start_matches('@');
            forge::use_account(l)?;
            let who = forge::viewer(forge::GITHUB)?;
            if !who.eq_ignore_ascii_case(l) {
                bail!("gh returned a token for @{who}, not @{l}");
            }
            local.github_account = Some(l.to_string());
            local.save(dir)?;
            println!("orc acts as @{who} in {} ({})", dir.display(), project::LOCAL_FILE);
        }
        None => {
            local.github_account = None;
            local.save(dir)?;
        }
    }
    Ok(())
}

/// Agents load MCP servers and hooks only when a session starts, so a session
/// that was already open in this folder doesn't see open-recomp yet. Shouted,
/// because missing it means the agent silently works without shared knowledge.
fn print_restart_notice() {
    use std::io::IsTerminal;
    let (on, off) = if std::io::stdout().is_terminal() { ("\x1b[1m", "\x1b[0m") } else { ("", "") };
    println!(
        "\n{on}>>> RESTART YOUR AGENT SESSION NOW. <<<\n\
         IT LOADS OPEN-RECOMP ONLY WHEN A SESSION STARTS.{off}\n\
         Claude Code: /exit, then `claude --continue` here (desktop app: start a new session in this folder),\n\
         approve the open-recomp MCP server, and check it with /mcp.\n\
         Codex: quit, reopen here and trust the project. Other agents: reopen them in this folder.\n\
         Agents running this: tell the person to restart; your tools won't appear in this session."
    );
}

fn init(name: String, kb: String, scope: String, repo: Option<String>, coordinator: Option<String>) -> Result<()> {
    if !orc_kb::scope::is_valid(&scope) {
        bail!("invalid scope {scope:?}");
    }
    if kb != "self" {
        forge::check_repo(&kb)?;
    }
    if let Some(r) = &repo {
        forge::check_repo(r)?;
    }
    let root = std::env::current_dir()?;
    let project = Project { name, kb: kb.clone(), default_scope: scope, repo };
    let write_new = |rel: &str, text: String| -> Result<()> {
        let p = root.join(rel);
        if p.exists() {
            println!("kept existing {rel}");
            return Ok(());
        }
        std::fs::create_dir_all(p.parent().expect("has parent"))?;
        std::fs::write(&p, text)?;
        println!("wrote {rel}");
        Ok(())
    };
    write_new(orc_kb::PROJECT_FILE, toml::to_string(&project)?)?;
    if kb == "self" {
        let policy = orc_kb::Policy { coordinators: coordinator.into_iter().collect(), ..Default::default() };
        write_new(orc_kb::POLICY_FILE, toml::to_string(&policy)?)?;
        write_new(orc_kb::MODERATION_FILE, toml::to_string(&orc_kb::Moderation::default())?)?;
        write_new(&format!("{}/.gitkeep", orc_kb::FINDINGS_DIR), String::new())?;
        write_new(&format!("{}/.gitkeep", orc_kb::ENVS_DIR), String::new())?;
    }
    if let Some(r) = project.kb_repo() {
        for (label, color, desc) in attempts::LABELS {
            match forge::ensure_label(r, label, color, desc) {
                Ok(()) => println!("label {label} ready on {r}"),
                Err(e) => println!("could not create label {label} on {r}: {e}"),
            }
        }
    }
    Ok(())
}
