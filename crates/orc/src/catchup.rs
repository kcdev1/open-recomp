//! Part of `orc sweep`: run auto-merge for knowledge PRs it never saw.
//!
//! GitHub drops events during outages, and then a finding PR just sits there
//! with no checks. The sweep looks for open orc PRs that have no auto-merge
//! run for their current commit (or only failed ones) and dispatches the
//! workflow for them. Dispatch is the one kind of run the workflow token may
//! start. Runs are named `auto-merge PR <n> at <sha>` so they can be matched.

use crate::forge;
use anyhow::Result;
use chrono::{DateTime, Duration, Utc};
use serde_json::{json, Value};

pub const WORKFLOW: &str = "orc-automerge.yml";
/// Give the normal event this long before stepping in.
const GRACE_MINUTES: i64 = 10;
/// Stop retrying a commit after this many runs that didn't succeed.
const MAX_TRIES: usize = 3;

#[derive(Debug, PartialEq)]
pub enum Decision {
    /// A run is queued, running, or already went through.
    Covered,
    Dispatch,
    GiveUp,
}

/// From the (status, conclusion) of every run for one PR commit.
pub fn decide(runs: &[(&str, &str)]) -> Decision {
    if runs.iter().any(|(s, c)| *s != "completed" || *c == "success") {
        return Decision::Covered;
    }
    if runs.len() >= MAX_TRIES {
        Decision::GiveUp
    } else {
        Decision::Dispatch
    }
}

pub fn run_name(pr: u64, sha: &str) -> String {
    format!("auto-merge PR {pr} at {sha}")
}

fn is_knowledge_pr(p: &Value) -> bool {
    let body = p["body"].as_str().unwrap_or_default();
    (body.contains("<!-- orc:finding") || body.contains("<!-- orc:game"))
        && p["draft"].as_bool() != Some(true)
        && !p["labels"].as_array().into_iter().flatten().any(|l| l["name"] == crate::attempts::LABEL_NEEDS_HUMAN)
}

pub fn run(repo: &str, dry_run: bool, now: DateTime<Utc>) -> Result<Vec<String>> {
    if !forge::is_github(repo) {
        return Ok(vec![]);
    }
    let prs: Vec<Value> = forge::api_list(&format!("repos/{repo}/pulls?state=open&per_page=100"))?
        .into_iter()
        .filter(is_knowledge_pr)
        .filter(|p| {
            p["updated_at"]
                .as_str()
                .and_then(|t| DateTime::parse_from_rfc3339(t).ok())
                .is_some_and(|t| now - t.with_timezone(&Utc) > Duration::minutes(GRACE_MINUTES))
        })
        .collect();
    if prs.is_empty() {
        return Ok(vec![]);
    }
    let runs = forge::api("GET", &format!("repos/{repo}/actions/workflows/{WORKFLOW}/runs?per_page=100"), None)?;
    let runs = runs["workflow_runs"].as_array().cloned().unwrap_or_default();
    let mut log = Vec::new();
    for p in prs {
        let (Some(n), Some(sha)) = (p["number"].as_u64(), p["head"]["sha"].as_str()) else { continue };
        let name = run_name(n, sha);
        let mine: Vec<(&str, &str)> = runs
            .iter()
            .filter(|r| r["display_title"].as_str() == Some(name.as_str()))
            .map(|r| (r["status"].as_str().unwrap_or(""), r["conclusion"].as_str().unwrap_or("")))
            .collect();
        match decide(&mine) {
            Decision::Covered => {}
            Decision::GiveUp => {
                log.push(format!("PR #{n}: auto-merge failed {} times, left for a maintainer", mine.len()))
            }
            Decision::Dispatch => {
                if !dry_run {
                    let base = p["base"]["ref"].as_str().unwrap_or("main");
                    forge::api(
                        "POST",
                        &format!("repos/{repo}/actions/workflows/{WORKFLOW}/dispatches"),
                        Some(&json!({ "ref": base, "inputs": { "pr": n.to_string(), "sha": sha } })),
                    )?;
                }
                let why = if mine.is_empty() { "never ran" } else { "only failed runs" };
                log.push(format!("PR #{n}: auto-merge {why} for {}, dispatched", &sha[..sha.len().min(7)]));
            }
        }
    }
    Ok(log)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decisions() {
        assert_eq!(decide(&[]), Decision::Dispatch);
        assert_eq!(decide(&[("completed", "failure")]), Decision::Dispatch);
        assert_eq!(decide(&[("completed", "failure"), ("in_progress", "")]), Decision::Covered);
        assert_eq!(decide(&[("completed", "cancelled"), ("completed", "success")]), Decision::Covered);
        assert_eq!(decide(&[("completed", "failure"); 3]), Decision::GiveUp);
    }

    #[test]
    fn only_unreviewed_knowledge_prs() {
        let pr = |body: &str, labels: Value| json!({ "body": body, "draft": false, "labels": labels });
        assert!(is_knowledge_pr(&pr("x <!-- orc:finding {} -->", json!([]))));
        assert!(is_knowledge_pr(&pr("<!-- orc:game {} -->", json!([{ "name": "approved" }]))));
        assert!(!is_knowledge_pr(&pr("<!-- orc:finding -->", json!([{ "name": "orc:needs-human" }]))));
        assert!(!is_knowledge_pr(&pr("a normal code change", json!([]))));
    }
}
