//! `orc dashboard`: builds a static dashboard (GitHub Pages) from the
//! knowledge base and GitHub issues. An Action reruns it on every change, so
//! the page is near-live without any server; the page polls `data.json`.
//!
//! The hub (this repo) also lists other projects in `registry.toml`:
//!
//! ```toml
//! [[projects]]
//! repo = "someone/some-game-recomp-kb"
//! ```

use crate::attempts::{self, Hw};
use crate::check::field;
use crate::forge;
use crate::project::{data_dir, git};
use anyhow::{Context, Result};
use chrono::{SecondsFormat, Utc};
use orc_kb::{FsSource, Kb, Project, PROJECT_FILE};
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub const REGISTRY_FILE: &str = "registry.toml";
const MAX_ACTIVITY: usize = 400;
const MAX_BODY: usize = 4000;

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Registry {
    #[serde(default)]
    projects: Vec<RegistryEntry>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RegistryEntry {
    /// GitHub owner/name of the project's knowledge repo.
    repo: String,
}

struct Source {
    repo: Option<String>,
    root: PathBuf,
}

pub fn build(root: &Path, hub_repo: Option<&str>, site: &Path, out: &Path, offline: bool) -> Result<()> {
    std::fs::create_dir_all(out)?;
    if site.is_dir() {
        copy_dir(site, out).with_context(|| format!("copying {}", site.display()))?;
    } else {
        eprintln!(
            "orc dashboard: {} not found; writing data.json only (build the site with `npm run build` in web/)",
            site.display()
        );
    }

    let mut sources = vec![Source { repo: hub_repo.map(String::from), root: root.to_path_buf() }];
    let mut warnings: Vec<String> = Vec::new();
    if let Ok(text) = std::fs::read_to_string(root.join(REGISTRY_FILE)) {
        let reg: Registry = toml::from_str(&text).with_context(|| format!("invalid {REGISTRY_FILE}"))?;
        for e in reg.projects {
            if forge::check_repo(&e.repo).is_err() || Some(e.repo.as_str()) == hub_repo {
                continue;
            }
            if offline {
                continue;
            }
            match fetch(&e.repo) {
                Ok(dir) => sources.push(Source { repo: Some(e.repo), root: dir }),
                Err(err) => warnings.push(format!("{}: {err:#}", e.repo)),
            }
        }
    }

    let mut d = Data::default();
    for s in &sources {
        if let Err(e) = d.add_project(s, out, offline) {
            warnings.push(format!("{}: {e:#}", s.repo.as_deref().unwrap_or("local")));
        }
    }
    d.activity.sort_by(|a, b| b["time"].as_str().cmp(&a["time"].as_str()));
    d.activity.truncate(MAX_ACTIVITY);
    for w in &warnings {
        eprintln!("orc dashboard: {w}");
    }

    let data = json!({
        "generated_at": Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true),
        "hub": hub_repo,
        "projects": d.projects,
        "games": d.games,
        "findings": d.findings,
        "attempts": d.attempts,
        "closed_attempts": d.closed,
        "problems": d.problems,
        "requests": d.requests,
        "people": d.people.into_values().collect::<Vec<_>>(),
        "moderation": d.moderation,
        "pulls": d.pulls,
        "tests": d.tests,
        "merged": d.merged,
        "envs": d.envs,
        "activity": d.activity,
        "warnings": warnings,
    });
    std::fs::write(out.join("data.json"), serde_json::to_vec(&data)?)?;
    Ok(())
}

/// Shallow clone (or refresh) a registered project's knowledge repo.
fn fetch(repo: &str) -> Result<PathBuf> {
    let dir = data_dir().join("registry").join(repo);
    if dir.join(".git").exists() {
        git(Some(&dir), &["fetch", "--quiet", "--depth", "1", "origin"])?;
        git(Some(&dir), &["reset", "--quiet", "--hard", "FETCH_HEAD"])?;
    } else {
        std::fs::create_dir_all(dir.parent().expect("has parent"))?;
        let url = forge::git_url(repo);
        git(None, &["clone", "--quiet", "--depth", "1", &url, &dir.to_string_lossy()])?;
    }
    Ok(dir)
}

#[derive(Default)]
struct Data {
    projects: Vec<Value>,
    games: Vec<Value>,
    findings: Vec<Value>,
    attempts: Vec<Value>,
    closed: Vec<Value>,
    problems: Vec<Value>,
    requests: Vec<Value>,
    people: BTreeMap<String, Value>,
    pulls: Vec<Value>,
    tests: Vec<Value>,
    merged: Vec<Value>,
    moderation: Vec<Value>,
    envs: Map<String, Value>,
    activity: Vec<Value>,
}

fn s(v: &Value, k: &str) -> String {
    v[k].as_str().unwrap_or_default().to_string()
}

fn truncate(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_string()
    } else {
        format!("{}...", text.chars().take(max).collect::<String>())
    }
}

impl Data {
    fn event(&mut self, time: &str, kind: &str, repo: &str, who: &str, text: &str, target: Value) {
        self.activity
            .push(json!({ "time": time, "type": kind, "repo": repo, "who": who, "text": text, "target": target }));
    }

    fn add_project(&mut self, src: &Source, out: &Path, offline: bool) -> Result<()> {
        let kb = Kb::load(&FsSource::new(&src.root));
        let project: Option<Project> =
            std::fs::read_to_string(src.root.join(PROJECT_FILE)).ok().and_then(|t| toml::from_str(&t).ok());
        let repo = src.repo.clone().unwrap_or_else(|| "local".into());
        let blob = |path: &str| src.repo.as_ref().map(|r| forge::file_url(r, path));

        self.projects.push(json!({
            "repo": repo,
            "name": project.as_ref().map(|p| p.name.clone()).unwrap_or_else(|| repo.clone()),
            "default_scope": project.as_ref().map(|p| p.default_scope.clone()),
            "url": src.repo.as_ref().map(|r| forge::web_url(r)),
            "findings": kb.findings.len(),
            "games": kb.games.len(),
        }));

        let t = &kb.policy.trust;
        for r in orc_kb::reputation::reputation(&kb).into_values() {
            let trusted = kb.policy.is_coordinator(&r.login)
                || (!r.quarantined && r.contributions() >= t.auto_merge_after && r.score >= t.min_reputation);
            let mut v = serde_json::to_value(&r)?;
            v["trusted"] = json!(trusted);
            v["coordinator"] = json!(kb.policy.is_coordinator(&r.login));
            v["repo"] = json!(repo);
            self.people.insert(format!("{repo}|{}", r.login.to_ascii_lowercase()), v);
        }
        self.moderation.push(json!({
            "repo": repo,
            "coordinators": kb.policy.coordinators,
            "quarantined_users": kb.moderation.quarantined_users,
            "quarantined_findings": kb.moderation.quarantined_findings,
            "max_active_attempts": kb.policy.attempts.max_active_per_user,
            "trust": kb.policy.trust,
        }));
        for (id, json) in &kb.envs {
            if let Ok(env) = serde_json::from_str::<orc_env::Environment>(json) {
                self.envs.insert(id.clone(), serde_json::to_value(Hw::from_env(&env))?);
            }
        }

        let suspects = kb.suspects();
        let stale = crate::recheck::stale(&src.root, src.repo.as_deref(), kb.visible());
        for f in kb.visible() {
            let path = format!("{}/{}.md", orc_kb::FINDINGS_DIR, f.id);
            self.findings.push(json!({
                "id": f.id, "repo": repo, "scope": f.scope, "subject": f.subject, "kind": f.kind,
                "claim": f.claim, "status": f.status, "created": f.created,
                "author": f.author.github, "agent": f.author.agent, "model": f.author.model,
                "env": f.env, "attempt": f.attempt, "depends_on": f.depends_on,
                "evidence": f.evidence, "suspect": suspects.contains(&f.id),
                "reproductions": f.reproductions, "disputes": f.disputes,
                "retracted_reason": f.retracted_reason,
                "pins": f.pins, "code_changed": stale.get(&f.id), "applies_to": f.applies_to,
                "body": truncate(&f.body, MAX_BODY), "url": blob(&path),
            }));
            self.event(&f.created, "finding", &repo, &f.author.github, &f.subject, json!({ "finding": f.id }));
            for r in &f.reproductions {
                let kind = if r.result == orc_kb::ReproResult::Reproduced { "reproduced" } else { "not-reproduced" };
                self.event(&r.date, kind, &repo, &r.github, &f.subject, json!({ "finding": f.id }));
            }
            for x in &f.disputes {
                self.event(&x.date, "disputed", &repo, &x.github, &f.subject, json!({ "finding": f.id }));
            }
        }

        for (path, g) in kb.games.values() {
            let cover = match &g.cover {
                Some(c) if c.starts_with("https://") => Some(c.clone()),
                Some(c) => copy_cover(&src.root, c, &repo, out),
                None => None,
            };
            let mut v = serde_json::to_value(g)?;
            v["added"] = json!(added_date(&src.root, path));
            v["scope"] = json!(g.scope());
            v["repo"] = json!(repo);
            v["cover"] = json!(cover);
            v["support_map"] = json!(g.support_map());
            self.games.push(v);
        }

        let Some(gh_repo) = src.repo.as_deref().filter(|_| !offline) else { return Ok(()) };
        self.add_github(gh_repo)
    }

    fn add_github(&mut self, repo: &str) -> Result<()> {
        let mut attempt_numbers = BTreeSet::new();
        for a in attempts::list(repo)? {
            attempt_numbers.insert(a.number);
            self.event(&a.created_at, "attempt-opened", repo, &a.author, &a.title, json!({ "attempt": a.number }));
            self.attempts.push(json!({
                "repo": repo, "number": a.number, "url": a.url, "title": a.title, "author": a.author,
                "scope": a.meta.scope, "state": a.meta.state, "lease_expires": a.meta.lease_expires,
                "lease_hours": a.meta.lease_hours, "agent": a.meta.agent, "model": a.meta.model,
                "hw": a.meta.hw, "env": a.meta.env, "problem": a.meta.problem, "comments": a.comments,
                "created_at": a.created_at, "updated_at": a.updated_at,
                "hypothesis": field(&a.body, "Hypothesis"), "approach": field(&a.body, "Approach"),
                "problem_text": field(&a.body, "Problem"),
            }));
        }

        let closed = forge::api(
            "GET",
            &format!(
                "repos/{repo}/issues?labels={}&state=closed&sort=updated&direction=desc&per_page=50",
                attempts::LABEL_ATTEMPT
            ),
            None,
        )?;
        for v in closed.as_array().into_iter().flatten() {
            let Some(a) = attempts::from_issue(v) else { continue };
            attempt_numbers.insert(a.number);
            let closed_at = s(v, "closed_at");
            let reason = s(v, "state_reason");
            self.event(&a.created_at, "attempt-opened", repo, &a.author, &a.title, json!({ "attempt": a.number }));
            self.event(
                &closed_at,
                "attempt-closed",
                repo,
                &a.author,
                &a.title,
                json!({ "attempt": a.number, "reason": reason }),
            );
            self.closed.push(json!({
                "repo": repo, "number": a.number, "url": a.url, "title": a.title, "author": a.author,
                "scope": a.meta.scope, "hw": a.meta.hw, "closed_at": closed_at, "reason": reason,
                "created_at": a.created_at,
            }));
        }

        let problems = forge::api(
            "GET",
            &format!(
                "repos/{repo}/issues?labels={}&state=all&sort=updated&direction=desc&per_page=50",
                attempts::LABEL_PROBLEM
            ),
            None,
        )?;
        for v in problems.as_array().into_iter().flatten() {
            self.problems.push(json!({
                "repo": repo, "number": v["number"], "url": v["html_url"], "title": v["title"], "state": v["state"],
                "author": v["user"]["login"], "created_at": v["created_at"],
                "sub_issues": v["sub_issues_summary"],
            }));
        }

        // Pull requests for the coordinator queue: open ones, and recent
        // merges of knowledge changes (to roll back if needed).
        let pr = |v: &Value| {
            let labels: Vec<Value> =
                v["labels"].as_array().into_iter().flatten().filter_map(|l| l.get("name").cloned()).collect();
            let body = s(v, "body");
            let kind = if body.contains("<!-- orc:finding") {
                "finding"
            } else if body.contains("<!-- orc:game") {
                "game"
            } else {
                "other"
            };
            json!({
                "repo": repo, "number": v["number"], "title": v["title"], "url": v["html_url"],
                "author": v["user"]["login"], "created_at": v["created_at"], "merged_at": v["merged_at"],
                "draft": v["draft"], "labels": labels, "kind": kind,
            })
        };
        let open_prs = forge::api("GET", &format!("repos/{repo}/pulls?state=open&per_page=100"), None)?;
        self.pulls.extend(open_prs.as_array().into_iter().flatten().map(pr));
        let closed = forge::api(
            "GET",
            &format!("repos/{repo}/pulls?state=closed&sort=updated&direction=desc&per_page=30"),
            None,
        )?;
        self.merged.extend(
            closed
                .as_array()
                .into_iter()
                .flatten()
                .filter(|v| !v["merged_at"].is_null() && s(v, "body").contains("<!-- orc:"))
                .map(pr),
        );

        // Test requests and their results.
        for t in crate::testreq::list(repo)? {
            let results = crate::testreq::results(repo, t.number).unwrap_or_default();
            self.event(&t.created_at, "test-requested", repo, &t.author, &t.title, json!({ "url": t.url }));
            for r in &results {
                let outcome = r["result"].as_str().unwrap_or_default();
                let who = r["author"].as_str().unwrap_or_default();
                let date = r["date"].as_str().unwrap_or_default();
                self.event(date, &format!("test-{outcome}"), repo, who, &t.title, json!({ "url": r["url"] }));
            }
            let mut v = serde_json::to_value(&t)?;
            v["repo"] = json!(repo);
            v["results"] = json!(results);
            self.tests.push(v);
        }

        // Unapproved "Add a game" submissions, for the Unfiltered page.
        let reqs = forge::api(
            "GET",
            &format!("repos/{repo}/issues?labels={}&state=open&per_page=100", crate::requests::LABEL_REQUEST),
            None,
        )?;
        for v in reqs.as_array().into_iter().flatten() {
            let fields = crate::requests::parse_form(&s(v, "body"));
            let (game, errors) = match crate::requests::game_from_form(&fields) {
                Ok(g) => {
                    let mut gv = serde_json::to_value(&g)?;
                    gv["scope"] = json!(g.scope());
                    gv["repo"] = json!(repo);
                    (gv, Vec::new())
                }
                Err(e) => (Value::Null, e),
            };
            self.requests.push(json!({
                "repo": repo, "number": v["number"], "url": v["html_url"], "title": v["title"],
                "author": v["user"]["login"], "created_at": v["created_at"], "comments": v["comments"],
                "game": game, "errors": errors,
                "name": fields.get("Original game name"), "console": fields.get("Console"),
            }));
        }

        // Progress notes and other comments on attempts.
        let comments =
            forge::api("GET", &format!("repos/{repo}/issues/comments?sort=created&direction=desc&per_page=100"), None)?;
        for c in comments.as_array().into_iter().flatten() {
            let n = s(c, "issue_url").rsplit('/').next().and_then(|x| x.parse::<u64>().ok());
            let Some(n) = n.filter(|n| attempt_numbers.contains(n)) else { continue };
            let body = s(c, "body");
            let (kind, text) = if let Some(t) = body.strip_prefix("**Progress:** ") {
                ("progress", t.to_string())
            } else if body.starts_with("**New finding**") {
                continue; // already shown as a finding
            } else if ["**Succeeded:** ", "**Failed:** ", "**Abandoned:** "].iter().any(|p| body.starts_with(p)) {
                ("outcome", body.replacen("**", "", 2))
            } else {
                ("comment", body.replace("**", ""))
            };
            let who = c["user"]["login"].as_str().unwrap_or_default();
            let who = if who == "github-actions[bot]" { "orc sweep" } else { who };
            self.event(
                &s(c, "created_at"),
                kind,
                repo,
                who,
                &truncate(&text, 300),
                json!({ "attempt": n, "url": c["html_url"] }),
            );
        }
        Ok(())
    }
}

/// When a catalog file first appeared in git (None in shallow or non-git checkouts).
fn added_date(root: &Path, path: &str) -> Option<String> {
    let out = git(Some(root), &["log", "--diff-filter=A", "--follow", "--format=%cI", "--", path]).ok()?;
    out.lines().last().map(|l| l.trim().to_string()).filter(|l| !l.is_empty())
}

/// Copy a built site into the output directory (skips any stale data.json).
fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        let name = e.file_name();
        let (src, dst) = (e.path(), to.join(&name));
        if e.file_type()?.is_dir() {
            copy_dir(&src, &dst)?;
        } else if name != "data.json" {
            std::fs::copy(&src, &dst)?;
        }
    }
    Ok(())
}

/// Copy a cover from the knowledge repo into the site, return its site path.
fn copy_cover(root: &Path, cover: &str, repo: &str, out: &Path) -> Option<String> {
    if !orc_kb::game::is_cover(cover) {
        return None;
    }
    let name = Path::new(cover).file_name()?.to_string_lossy().to_string();
    let dir_name = repo.replace('/', "__");
    let rel = format!("covers/{dir_name}/{name}");
    let dest = out.join(&rel);
    std::fs::create_dir_all(dest.parent()?).ok()?;
    std::fs::copy(root.join(cover), &dest).ok()?;
    Some(rel)
}

/// For tests and previews: number of entries per section.
#[allow(dead_code)]
pub fn summary(data: &Value) -> BTreeMap<&'static str, usize> {
    ["games", "findings", "attempts", "closed_attempts", "problems", "activity"]
        .into_iter()
        .map(|k| (k, data[k].as_array().map_or(0, |a| a.len())))
        .collect()
}
