//! Test requests: "someone with an AMD card on Windows, please run this".
//! Issues labeled `orc:test-request`; testers' agents list the ones that fit
//! their machine and report results, which carry the tester's hardware.

use crate::attempts::{Hw, LABEL_AGENT};
use crate::forge;
use crate::state::LocalState;
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fmt::Write;

pub const LABEL_TEST: &str = "orc:test-request";
const MARK: &str = "<!-- orc:test ";
const RESULT_MARK: &str = "<!-- orc:test-result ";

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Wants {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gpu_vendors: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub os: Vec<String>,
}

impl Wants {
    /// Does a machine fit? Empty lists mean "any".
    pub fn fits(&self, hw: &Hw) -> bool {
        (self.gpu_vendors.is_empty() || self.gpu_vendors.iter().any(|v| hw.gpu_vendors.contains(v)))
            && (self.os.is_empty() || self.os.contains(&hw.os))
    }

    pub fn label(&self) -> String {
        let g = if self.gpu_vendors.is_empty() { "any GPU".to_string() } else { self.gpu_vendors.join("/") };
        let o = if self.os.is_empty() { "any OS".to_string() } else { self.os.join("/") };
        format!("{g} on {o}")
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Meta {
    pub v: u32,
    pub scope: String,
    #[serde(default)]
    pub wants: Wants,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finding: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attempt: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub build: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
    Pass,
    Fail,
    Partial,
}

#[derive(Debug, Clone, Serialize)]
pub struct TestRequest {
    pub number: u64,
    pub title: String,
    pub url: String,
    pub author: String,
    pub created_at: String,
    pub comments: u64,
    pub meta: Meta,
}

fn clean(s: &str) -> String {
    s.replace("<!--", "&lt;!--").replace("-->", "--&gt;").trim().to_string()
}

fn norm_list(v: &[String], allowed: &[&str]) -> Result<Vec<String>> {
    v.iter()
        .map(|x| {
            let x = x.to_ascii_lowercase();
            if allowed.contains(&x.as_str()) {
                Ok(x)
            } else {
                bail!("{x:?} isn't one of {}", allowed.join(", "))
            }
        })
        .collect()
}

pub const GPU_VENDORS: &[&str] = &["nvidia", "amd", "intel", "apple", "qualcomm", "arm"];
pub const OSES: &[&str] = &["windows", "linux", "macos"];

pub struct RequestArgs<'a> {
    pub scope: &'a str,
    pub what: &'a str,
    pub steps: &'a str,
    pub expect: &'a str,
    pub gpu_vendors: Vec<String>,
    pub os: Vec<String>,
    pub finding: Option<String>,
    pub attempt: Option<u64>,
    pub build: Option<String>,
}

pub fn request(repo: &str, a: RequestArgs) -> Result<TestRequest> {
    if !orc_kb::scope::is_valid(a.scope) {
        bail!("invalid scope {:?}", a.scope);
    }
    for (name, v, max) in [("what", a.what, 200), ("steps", a.steps, 3000), ("expect", a.expect, 1000)] {
        if v.trim().len() < 3 || v.len() > max {
            bail!("{name} must be 3-{max} characters");
        }
    }
    if let Some(f) = &a.finding {
        if !orc_kb::finding::is_valid_id(f) {
            bail!("{f:?} is not a finding id");
        }
    }
    let meta = Meta {
        v: 1,
        scope: a.scope.to_string(),
        wants: Wants { gpu_vendors: norm_list(&a.gpu_vendors, GPU_VENDORS)?, os: norm_list(&a.os, OSES)? },
        finding: a.finding,
        attempt: a.attempt,
        build: a.build.map(|b| clean(&b)).filter(|b| !b.is_empty() && b.len() <= 200),
    };
    let mut links = String::new();
    if let Some(f) = &meta.finding {
        let _ = writeln!(links, "**Checks finding:** `{f}`");
    }
    if let Some(n) = meta.attempt {
        let _ = writeln!(links, "**From attempt:** #{n}");
    }
    if let Some(b) = &meta.build {
        let _ = writeln!(links, "**Build:** `{b}`");
    }
    let body = format!(
        "{MARK}{} -->\n**Scope:** `{}`\n**Wanted hardware:** {}\n{links}\n**What to test:** {}\n\n**Steps:**\n{}\n\n**Expected:** {}\n\n---\n\
         _Test request opened through open-recomp. Report with `orc test report {{n}} --result pass|fail` or your agent's \
         report_test tool; your hardware profile is attached automatically. Never share game files._\n",
        serde_json::to_string(&meta)?,
        clean(&meta.scope),
        meta.wants.label(),
        clean(a.what),
        clean(a.steps),
        clean(a.expect),
    );
    let title = format!("[test] {}", a.what.split_whitespace().collect::<Vec<_>>().join(" "));
    let v = forge::api(
        "POST",
        &format!("repos/{repo}/issues"),
        Some(&json!({ "title": title, "body": body, "labels": [LABEL_AGENT, LABEL_TEST] })),
    )?;
    let n = v["number"].as_u64().context("no issue number")?;
    // Fill in the issue number in the footer hint.
    let body = v["body"].as_str().unwrap_or_default().replace("{n}", &n.to_string());
    let _ = forge::api("PATCH", &format!("repos/{repo}/issues/{n}"), Some(&json!({ "body": body })));
    from_issue(&v).context("unexpected issue")
}

fn parse_meta(body: &str) -> Option<Meta> {
    let first = body.lines().next()?;
    serde_json::from_str(first.strip_prefix(MARK)?.strip_suffix("-->")?.trim()).ok()
}

pub fn from_issue(v: &Value) -> Option<TestRequest> {
    Some(TestRequest {
        number: v["number"].as_u64()?,
        title: v["title"].as_str()?.to_string(),
        url: v["html_url"].as_str()?.to_string(),
        author: v["user"]["login"].as_str()?.to_string(),
        created_at: v["created_at"].as_str().unwrap_or_default().to_string(),
        comments: v["comments"].as_u64().unwrap_or(0),
        meta: parse_meta(v["body"].as_str().unwrap_or_default())?,
    })
}

pub fn list(repo: &str) -> Result<Vec<TestRequest>> {
    let items = forge::api_list(&format!("repos/{repo}/issues?labels={LABEL_TEST}&state=open&per_page=100"))?;
    Ok(items.iter().filter(|v| v["pull_request"].is_null()).filter_map(from_issue).collect())
}

/// Result comments: (author, outcome, hardware, notes, date).
pub fn results(repo: &str, n: u64) -> Result<Vec<Value>> {
    let comments = forge::api_list(&format!("repos/{repo}/issues/{n}/comments?per_page=100"))?;
    Ok(comments.iter().filter_map(result_of).collect())
}

pub fn result_of(c: &Value) -> Option<Value> {
    let body = c["body"].as_str()?;
    let first = body.lines().next()?;
    let mut v: Value = serde_json::from_str(first.strip_prefix(RESULT_MARK)?.strip_suffix("-->")?.trim()).ok()?;
    v["author"] = c["user"]["login"].clone();
    v["date"] = c["created_at"].clone();
    v["url"] = c["html_url"].clone();
    Some(v)
}

pub fn report(repo: &str, n: u64, outcome: Outcome, notes: &str, env: &orc_env::Environment) -> Result<String> {
    if notes.len() > 3000 {
        bail!("notes must be at most 3000 characters");
    }
    let v = forge::api("GET", &format!("repos/{repo}/issues/{n}"), None)?;
    if from_issue(&v).is_none() {
        bail!("#{n} is not a test request");
    }
    if v["state"] == "closed" {
        bail!("#{n} is closed");
    }
    let hw = Hw::from_env(env);
    let word = match outcome {
        Outcome::Pass => "PASS",
        Outcome::Fail => "FAIL",
        Outcome::Partial => "PARTIAL",
    };
    let meta = json!({ "v": 1, "result": outcome, "env": env.fingerprint(), "hw": hw });
    let body = format!(
        "{RESULT_MARK}{meta} -->\n**Test result: {word}** on {}\n\n{}",
        clean(&hw.summary),
        if notes.trim().is_empty() { "_No notes._".to_string() } else { clean(notes) }
    );
    let c = forge::api("POST", &format!("repos/{repo}/issues/{n}/comments"), Some(&json!({ "body": body })))?;
    let _ = LocalState::update(|s| s.touch(repo, n));
    Ok(c["html_url"].as_str().unwrap_or_default().to_string())
}

pub fn close(repo: &str, n: u64, summary: &str) -> Result<()> {
    let me = forge::viewer(repo)?;
    let v = forge::api("GET", &format!("repos/{repo}/issues/{n}"), None)?;
    let t = from_issue(&v).context("not a test request")?;
    if !t.author.eq_ignore_ascii_case(&me) {
        bail!("#{n} was requested by @{}; they or a maintainer close it", t.author);
    }
    forge::api(
        "POST",
        &format!("repos/{repo}/issues/{n}/comments"),
        Some(&json!({ "body": format!("**Closed:** {}", clean(summary)) })),
    )?;
    forge::api(
        "PATCH",
        &format!("repos/{repo}/issues/{n}"),
        Some(&json!({ "state": "closed", "state_reason": "completed" })),
    )?;
    Ok(())
}

pub fn list_text(tests: &[TestRequest], mine: &Hw) -> String {
    if tests.is_empty() {
        return "No open test requests.\n".into();
    }
    let mut s = String::new();
    for t in tests {
        let fit = if t.meta.wants.fits(mine) { "fits your machine" } else { "needs other hardware" };
        let _ = writeln!(
            s,
            "- #{} @{} [{}; {fit}] {}: {}",
            t.number,
            t.author,
            t.meta.wants.label(),
            t.meta.scope,
            t.title.trim_start_matches("[test] ")
        );
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wants_and_meta() {
        let hw = Hw { os: "windows".into(), gpu_vendors: vec!["amd".into()], summary: String::new() };
        assert!(Wants::default().fits(&hw));
        assert!(Wants { gpu_vendors: vec!["amd".into()], os: vec![] }.fits(&hw));
        assert!(!Wants { gpu_vendors: vec!["nvidia".into()], os: vec![] }.fits(&hw));
        assert!(!Wants { gpu_vendors: vec![], os: vec!["linux".into()] }.fits(&hw));
        assert!(norm_list(&["AMD".into()], GPU_VENDORS).is_ok());
        assert!(norm_list(&["voodoo".into()], GPU_VENDORS).is_err());
        let m =
            Meta { v: 1, scope: "a/b".into(), wants: Wants::default(), finding: None, attempt: Some(3), build: None };
        let body = format!("{MARK}{} -->\nrest", serde_json::to_string(&m).unwrap());
        assert_eq!(parse_meta(&body), Some(m));
        let c = json!({"body": "<!-- orc:test-result {\"v\":1,\"result\":\"fail\"} -->\n**Test result: FAIL**", "user": {"login": "bob"}, "created_at": "t", "html_url": "u"});
        assert_eq!(result_of(&c).unwrap()["result"], "fail");
    }
}
