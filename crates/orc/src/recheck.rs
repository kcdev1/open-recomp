//! Findings pinned to code (`pins`: file + commit) get flagged when those
//! files changed since, in the local checkout of the project's code, so stale
//! knowledge doesn't keep being trusted silently.

use crate::project::git;
use anyhow::{bail, Result};
use orc_kb::{Finding, Pin};
use std::collections::BTreeMap;
use std::path::Path;

/// Pins for `files` at the checkout's current commit. Files must be tracked.
pub fn pins_for(dir: &Path, files: &[String]) -> Result<Vec<Pin>> {
    if files.is_empty() {
        return Ok(Vec::new());
    }
    let head = git(Some(dir), &["rev-parse", "HEAD"])?.trim().to_string();
    let mut pins = Vec::new();
    for f in files {
        let f = f.trim_start_matches("./");
        if git(Some(dir), &["ls-files", "--error-unmatch", "--", f]).is_err() {
            bail!("{f} is not a tracked file in {}", dir.display());
        }
        pins.push(Pin { path: f.to_string(), commit: head.clone() });
    }
    Ok(pins)
}

/// Pinned files of `f` that changed after their pinned commit in `dir`.
/// None when the finding has no pins, is about another repo, or the pinned
/// commit isn't in this checkout.
pub fn changed(dir: &Path, project_repo: Option<&str>, f: &Finding) -> Option<Vec<String>> {
    if f.pins.is_empty() {
        return None;
    }
    if let (Some(code), Some(here)) = (f.code_repo.as_deref(), project_repo) {
        if !code.eq_ignore_ascii_case(here) {
            return None;
        }
    }
    let mut out = Vec::new();
    for p in &f.pins {
        if git(Some(dir), &["cat-file", "-e", &format!("{}^{{commit}}", p.commit)]).is_err() {
            return None;
        }
        let range = format!("{}..HEAD", p.commit);
        match git(Some(dir), &["log", "-1", "--format=%h", &range, "--", &p.path]) {
            Ok(s) if !s.trim().is_empty() => out.push(p.path.clone()),
            _ => {}
        }
    }
    Some(out)
}

/// id -> changed files, for findings whose pinned code changed.
pub fn stale<'a>(
    dir: &Path,
    project_repo: Option<&str>,
    findings: impl Iterator<Item = &'a Finding>,
) -> BTreeMap<String, Vec<String>> {
    findings
        .filter_map(|f| changed(dir, project_repo, f).filter(|c| !c.is_empty()).map(|c| (f.id.clone(), c)))
        .collect()
}

/// Mark `- F-xxx ...` lines whose finding has stale pins.
pub fn annotate(text: &str, stale: &BTreeMap<String, Vec<String>>) -> String {
    if stale.is_empty() {
        return text.to_string();
    }
    text.lines()
        .map(|l| {
            let id = l.strip_prefix("- ").and_then(|r| r.split_whitespace().next()).unwrap_or_default();
            match stale.get(id) {
                Some(files) => format!(
                    "{l} [CODE CHANGED since this was observed: {}; recheck before relying on it]",
                    files.join(", ")
                ),
                None => l.to_string(),
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
        + if text.ends_with('\n') { "\n" } else { "" }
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
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    #[test]
    fn flags_changed_pinned_files() {
        let dir = std::env::temp_dir().join(format!("orc-recheck-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        sh(&dir, &["init", "-q", "-b", "main"]);
        std::fs::write(dir.join("src/gpu.cpp"), "v1").unwrap();
        std::fs::write(dir.join("src/audio.cpp"), "v1").unwrap();
        sh(&dir, &["add", "-A"]);
        sh(&dir, &["commit", "-qm", "one"]);
        let pins = pins_for(&dir, &["src/gpu.cpp".into(), "./src/audio.cpp".into()]).unwrap();
        assert!(pins_for(&dir, &["nope.cpp".into()]).is_err());
        let mut f = Finding::parse("+++\nid = \"F-00000000aa\"\nscope = \"a\"\nsubject = \"gpu\"\nkind = \"behavior\"\nclaim = \"claim text here\"\nstatus = \"proposed\"\ncreated = \"2026-12-01T00:00:00Z\"\n[author]\ngithub = \"x\"\n+++\n").unwrap();
        f.pins = pins;
        assert_eq!(changed(&dir, None, &f), Some(vec![]));
        std::fs::write(dir.join("src/gpu.cpp"), "v2").unwrap();
        sh(&dir, &["commit", "-qam", "two"]);
        assert_eq!(changed(&dir, None, &f), Some(vec!["src/gpu.cpp".to_string()]));
        f.code_repo = Some("other/repo".into());
        assert_eq!(changed(&dir, Some("me/repo"), &f), None, "about another repo");
        let st = stale(&dir, None, std::iter::once(&Finding { code_repo: None, ..f.clone() }));
        assert!(annotate("- F-00000000aa [proposed] a: gpu\n- F-0000000bbb x\n", &st)
            .contains("CODE CHANGED since this was observed: src/gpu.cpp"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
