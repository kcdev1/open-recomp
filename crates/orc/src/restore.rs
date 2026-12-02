//! `orc restore`: recreate issues from `archive/issues/*.json` on a new
//! tracker (after a takedown, or when moving forges). Open attempts, problems,
//! test and game requests come back with their labels, a fresh lease for
//! attempts, and their full comment history in one comment, credited to the
//! original authors.

use crate::attempts::{self, State};
use crate::forge;
use anyhow::{Context, Result};
use chrono::{Duration, Utc};
use serde_json::{json, Value};
use std::fmt::Write;
use std::path::Path;

const MAX_HISTORY: usize = 60_000;

pub struct Plan {
    pub number: u64,
    pub title: String,
    pub labels: Vec<String>,
    pub body: String,
    pub history: Option<String>,
    pub closed: bool,
}

fn s(v: &Value, k: &str) -> String {
    v[k].as_str().unwrap_or_default().to_string()
}

/// What would be recreated from one archived issue.
pub fn plan(rec: &Value, lease_hours: u32) -> Plan {
    let number = rec["number"].as_u64().unwrap_or(0);
    let labels: Vec<String> =
        rec["labels"].as_array().into_iter().flatten().filter_map(|l| l.as_str().map(String::from)).collect();
    let mut body = s(rec, "body");
    // Attempts: same hidden state, but a fresh lease and active again.
    if let Some(mut m) = attempts::parse_meta(&body) {
        m.lease_hours = lease_hours;
        m.lease_expires = Utc::now() + Duration::hours(i64::from(lease_hours));
        m.state = State::Active;
        m.reminded = false;
        body = attempts::replace_meta(&body, &m);
    }
    let _ = write!(
        body,
        "\n\n_Restored from the open-recomp archive: originally #{number} by @{} on {}{}._\n",
        s(rec, "author"),
        s(rec, "created_at").get(..10).unwrap_or("?"),
        if s(rec, "url").is_empty() { String::new() } else { format!(" ({})", s(rec, "url")) }
    );
    let comments = rec["comments"].as_array().cloned().unwrap_or_default();
    let history = (!comments.is_empty()).then(|| {
        let mut h = format!("**History from the archive** ({} comments):\n\n", comments.len());
        for c in &comments {
            let entry = format!(
                "> **@{}** ({}):\n> {}\n\n",
                s(c, "author"),
                s(c, "created_at").get(..16).unwrap_or("?"),
                s(c, "body").replace('\n', "\n> ")
            );
            if h.len() + entry.len() > MAX_HISTORY {
                h.push_str("_(older entries truncated; see the archive)_\n");
                break;
            }
            h.push_str(&entry);
        }
        h
    });
    Plan { number, title: s(rec, "title"), labels, body, history, closed: s(rec, "state") == "closed" }
}

/// Recreate archived issues on `repo`. Only open ones unless `all`.
pub fn run(dir: &Path, repo: &str, all: bool, dry_run: bool, lease_hours: u32) -> Result<Vec<String>> {
    forge::check_repo(repo)?;
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .with_context(|| format!("reading {}", dir.display()))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    files.sort_by_key(|p| p.file_stem().and_then(|s| s.to_str()).and_then(|s| s.parse::<u64>().ok()).unwrap_or(0));
    let mut log = Vec::new();
    for f in files {
        let rec: Value =
            serde_json::from_str(&std::fs::read_to_string(&f)?).with_context(|| format!("{}", f.display()))?;
        let p = plan(&rec, lease_hours);
        if p.closed && !all {
            continue;
        }
        if dry_run {
            log.push(format!("would restore #{} {} [{}]", p.number, p.title, p.labels.join(", ")));
            continue;
        }
        // Labels the new tracker doesn't have yet are created on the fly.
        for l in &p.labels {
            let _ = forge::ensure_label(repo, l, "6e7781", "restored from the open-recomp archive");
        }
        let v = forge::api(
            "POST",
            &format!("repos/{repo}/issues"),
            Some(&json!({ "title": p.title, "body": p.body, "labels": p.labels })),
        )?;
        let n = v["number"].as_u64().context("no issue number")?;
        if let Some(h) = &p.history {
            forge::api("POST", &format!("repos/{repo}/issues/{n}/comments"), Some(&json!({ "body": h })))?;
        }
        if p.closed {
            forge::api("PATCH", &format!("repos/{repo}/issues/{n}"), Some(&json!({ "state": "closed" })))?;
        }
        log.push(format!("#{} -> #{n} {}", p.number, p.title));
    }
    Ok(log)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plans_attempts_with_fresh_leases() {
        let meta = r#"{"v":1,"scope":"a/b","owner":"x","lease_hours":2,"lease_expires":"2020-01-01T00:00:00Z","state":"expired","reminded":true}"#;
        let rec = json!({
            "number": 7, "title": "[attempt] t", "state": "open", "labels": ["orc:agent", "orc:attempt"],
            "author": "alice", "created_at": "2026-11-27T02:51:24Z", "url": "https://github.com/o/r/issues/7",
            "body": format!("<!-- orc:attempt {meta} -->\n**Scope:** `a/b`\n**Lease:** expired\n"),
            "comments": [{"author": "bob", "created_at": "2026-11-27T03:00:00Z", "body": "line1\nline2"}],
        });
        let p = plan(&rec, 72);
        let m = attempts::parse_meta(&p.body).unwrap();
        assert_eq!(m.state, State::Active);
        assert!(m.lease_expires > Utc::now());
        assert!(p.body.contains("originally #7 by @alice on 2026-11-27"));
        assert!(p.history.unwrap().contains("> **@bob** (2026-11-27T03:00):\n> line1\n> line2"));
        assert!(!p.closed);
    }
}
