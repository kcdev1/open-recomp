//! Findings still waiting in open pull requests. They're invisible in the
//! knowledge base until merged (a newcomer's first ones wait for a
//! maintainer), but other agents should still know about them: they show up
//! in search and context, clearly labeled as pending and unreviewed.
//!
//! `orc sync` fetches open PR heads into orc's own clone
//! (`refs/remotes/pr/<n>`) and records which PRs are open; reading them is
//! then local and works offline.

use crate::forge;
use crate::project::git;
use orc_kb::text::{closeness, term_set};
use orc_kb::{scope, FileSource, Finding, GitSource, FINDINGS_DIR};
use std::fmt::Write;
use std::path::Path;

const OPEN_PRS_FILE: &str = ".git/orc-open-prs.json";

/// Fetch open PR heads and remember their numbers. Best effort.
pub fn fetch(repo: &str, clone: &Path) {
    let Ok(prs) = forge::api_list(&format!("repos/{repo}/pulls?state=open&per_page=100")) else { return };
    let numbers: Vec<u64> = prs.iter().filter_map(|p| p["number"].as_u64()).collect();
    for n in &numbers {
        let spec = format!("+refs/pull/{n}/head:refs/remotes/pr/{n}");
        let _ = git(Some(clone), &["fetch", "--quiet", "origin", &spec]);
    }
    let _ = std::fs::write(clone.join(OPEN_PRS_FILE), serde_json::to_string(&numbers).unwrap_or_default());
}

/// (PR number, finding) for every new or changed finding in an open PR.
pub fn load(clone: &Path) -> Vec<(u64, Finding)> {
    let numbers: Vec<u64> = std::fs::read_to_string(clone.join(OPEN_PRS_FILE))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    let mut out = Vec::new();
    for n in numbers {
        let rev = format!("refs/remotes/pr/{n}");
        let Ok(base) = git(Some(clone), &["merge-base", "origin/HEAD", &rev]) else { continue };
        let range = format!("{}...{rev}", base.trim());
        let Ok(names) = git(Some(clone), &["diff", "--name-only", "--diff-filter=AM", &range, "--", FINDINGS_DIR])
        else {
            continue;
        };
        let Ok(src) = GitSource::new(clone, &rev) else { continue };
        for path in names.lines().filter(|p| p.ends_with(".md")) {
            if let Some(f) = src.read(path).and_then(|t| Finding::parse(&t).ok()) {
                out.push((n, f));
            }
        }
    }
    out
}

/// Pending findings related to `query` (all of them if it's empty) and `scope`.
pub fn matching<'a>(pending: &'a [(u64, Finding)], query: &str, scope_path: Option<&str>) -> Vec<&'a (u64, Finding)> {
    let q = term_set(query);
    pending
        .iter()
        .filter(|(_, f)| scope_path.is_none_or(|s| scope::related(&f.scope, s)))
        .filter(|(_, f)| {
            if q.is_empty() {
                return true;
            }
            let doc = term_set(&format!("{} {} {} {}", f.subject, f.claim, f.scope, f.body));
            let hits = q.iter().filter(|t| doc.iter().any(|d| closeness(t, d) > 0.0)).count();
            hits * 2 >= q.len()
        })
        .collect()
}

pub fn text(items: &[&(u64, Finding)]) -> String {
    if items.is_empty() {
        return String::new();
    }
    let mut s =
        String::from("Pending in open pull requests (not reviewed or merged yet; may change or be rejected):\n");
    for (n, f) in items {
        let _ = writeln!(s, "- {} [pending PR #{n}] {}: {} - {}", f.id, f.scope, f.subject, f.claim);
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    fn sh(dir: &Path, args: &[&str]) -> String {
        let out = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"])
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    #[test]
    fn reads_findings_from_open_pr_refs() {
        let dir = std::env::temp_dir().join(format!("orc-pending-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("kb/findings")).unwrap();
        sh(&dir, &["init", "-q", "-b", "main"]);
        std::fs::write(dir.join("kb/findings/.gitkeep"), "").unwrap();
        sh(&dir, &["add", "-A"]);
        sh(&dir, &["commit", "-qm", "base"]);
        let base = sh(&dir, &["rev-parse", "HEAD"]);
        sh(&dir, &["update-ref", "refs/remotes/origin/main", &base]);
        sh(&dir, &["symbolic-ref", "refs/remotes/origin/HEAD", "refs/remotes/origin/main"]);

        let f = Finding::parse(
            "+++\nid = \"F-00000000aa\"\nscope = \"platform/x360/game/abc/render\"\nsubject = \"skin shader precision\"\nkind = \"bug-cause\"\nclaim = \"Half-precision specular flushes to zero on RADV\"\nstatus = \"proposed\"\ncreated = \"2026-12-01T00:00:00Z\"\n[author]\ngithub = \"newbie\"\n+++\n",
        )
        .unwrap();
        std::fs::write(dir.join("kb/findings/F-00000000aa.md"), f.render()).unwrap();
        sh(&dir, &["add", "-A"]);
        sh(&dir, &["commit", "-qm", "pr"]);
        let head = sh(&dir, &["rev-parse", "HEAD"]);
        sh(&dir, &["update-ref", "refs/remotes/pr/5", &head]);
        sh(&dir, &["update-ref", "refs/remotes/pr/6", &head]); // closed: not listed as open
        std::fs::write(dir.join(OPEN_PRS_FILE), "[5]").unwrap();

        let p = load(&dir);
        assert_eq!(p.len(), 1);
        assert_eq!((p[0].0, p[0].1.id.as_str()), (5, "F-00000000aa"));
        assert_eq!(matching(&p, "shader precision on radeon", None).len(), 1);
        assert_eq!(matching(&p, "audio crackle", None).len(), 0);
        assert_eq!(matching(&p, "", Some("platform/ps2")).len(), 0);
        assert!(text(&matching(&p, "", None)).contains("[pending PR #5]"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
