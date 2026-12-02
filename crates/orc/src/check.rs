//! "Is anyone already on this?" Before an agent starts on a problem, it calls
//! `check_problem` with the user's description. orc finds similar open
//! attempts (cheap word matching to cast the net; the agent itself judges
//! which candidates really are the same problem), says who is on them, on
//! what hardware compared to this machine, and what their last progress was.

use crate::attempts::{self, Attempt, Hw, HwMatch, State};
use crate::context::{hits_text, PREAMBLE};
use crate::forge;
use crate::project::Ctx;
use anyhow::Result;
use orc_kb::scope;
use orc_kb::search::{search, Query};
use orc_kb::text::{similarity as text_similarity, term_set, Idf};
use std::fmt::Write;

/// Share of the query's meaning found in `doc`, against a background of other docs.
#[cfg(test)]
pub fn similarity_in(query: &str, doc: &str, background: &[String]) -> f64 {
    let sets: Vec<std::collections::HashSet<String>> = background.iter().map(|d| term_set(d)).collect();
    let idf = Idf::new(sets.iter());
    text_similarity(&term_set(query), &term_set(doc), &idf)
}

/// The human-written part of an attempt body (no hidden block, no footer).
fn problem_text(body: &str) -> String {
    body.lines().skip(1).take_while(|l| l.trim() != "---").collect::<Vec<_>>().join("\n")
}

pub fn field(body: &str, name: &str) -> Option<String> {
    let prefix = format!("**{name}:** ");
    body.lines().find_map(|l| l.strip_prefix(&prefix)).map(|s| s.trim().to_string())
}

fn short(s: &str, max: usize) -> String {
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.chars().count() <= max {
        s
    } else {
        format!("{}...", s.chars().take(max).collect::<String>())
    }
}

pub struct Candidate<'a> {
    pub attempt: &'a Attempt,
    pub score: f64,
}

/// Rank open attempts by similarity to a problem description.
pub fn rank<'a>(attempts: &'a [Attempt], text: &str, scope_path: Option<&str>) -> Vec<Candidate<'a>> {
    let live: Vec<&Attempt> = attempts.iter().filter(|a| a.meta.state != State::Expired).collect();
    let docs: Vec<std::collections::HashSet<String>> =
        live.iter().map(|a| term_set(&format!("{}\n{}", a.title, problem_text(&a.body)))).collect();
    let idf = Idf::new(docs.iter());
    let q = term_set(text);
    let mut c: Vec<Candidate> = live
        .iter()
        .zip(&docs)
        .map(|(a, d)| {
            let mut score = text_similarity(&q, d, &idf);
            if scope_path.is_some_and(|s| scope::related(&a.meta.scope, s)) {
                score += 0.15;
            }
            Candidate { attempt: a, score }
        })
        .filter(|c| c.score >= 0.3)
        .collect();
    c.sort_by(|a, b| b.score.total_cmp(&a.score));
    c.truncate(6);
    c
}

fn last_progress(repo: &str, a: &Attempt) -> Option<String> {
    if a.comments == 0 {
        return None;
    }
    let v =
        forge::api("GET", &format!("repos/{repo}/issues/{}/comments?per_page=1&page={}", a.number, a.comments), None)
            .ok()?;
    let c = v.as_array()?.first()?;
    let when = c["created_at"].as_str().unwrap_or_default().get(..10).unwrap_or_default().to_string();
    let body = c["body"].as_str()?;
    let body = body.strip_prefix("**Progress:** ").unwrap_or(body);
    Some(format!("{when}: {}", short(body, 280)))
}

fn hw_line(theirs: Option<&Hw>, mine: &Hw) -> (HwMatch, String) {
    let Some(t) = theirs else {
        return (HwMatch::Same, "hardware unknown".into());
    };
    let m = t.compare(mine);
    let vendors = if t.gpu_vendors.is_empty() { "unknown GPU".into() } else { t.gpu_vendors.join("+") };
    let note = match m {
        HwMatch::Same => format!("same GPU vendor and OS as you ({vendors}, {})", t.os),
        HwMatch::DifferentOs => format!("same GPU vendor ({vendors}) but on {} (you: {})", t.os, mine.os),
        HwMatch::DifferentGpu => format!(
            "DIFFERENT GPU vendor: they are on {vendors}, you are on {}; the cause and fix may differ on your hardware",
            if mine.gpu_vendors.is_empty() { "unknown".into() } else { mine.gpu_vendors.join("+") }
        ),
    };
    (m, format!("{note} [{}]", t.summary))
}

pub fn check(ctx: &Ctx, text: &str, scope_path: Option<&str>) -> Result<String> {
    let me_env = orc_env::Environment::collect();
    let mine = Hw::from_env(&me_env);
    let mut out = format!("{PREAMBLE}\n\nYour machine: {}\n\n", mine.summary);

    let attempts = match ctx.repo() {
        Ok(repo) => attempts::list(repo).map(|a| (repo.to_string(), a)).ok(),
        Err(_) => None,
    };
    let me = crate::publish::login(ctx).ok();
    let mut same = Vec::new();
    let mut different = Vec::new();
    if let Some((repo, all)) = &attempts {
        let ranked = rank(all, text, scope_path);
        if ranked.is_empty() {
            out.push_str("Similar open attempts: none found.\n\n");
        } else {
            out.push_str("Similar open attempts (judge yourself whether they are really the same problem):\n");
            for c in &ranked {
                let a = c.attempt;
                let (m, hw) = hw_line(a.meta.hw.as_ref(), &mine);
                let you = me.as_deref().is_some_and(|m| m.eq_ignore_ascii_case(&a.author));
                let label = a.meta.agent_label();
                let using = if label.is_empty() { String::new() } else { format!(" using {label}") };
                let who = format!("@{}{} in #{}{using}", a.author, if you { " (you)" } else { "" }, a.number);
                if m == HwMatch::DifferentGpu {
                    different.push(who)
                } else {
                    same.push(who)
                }
                let _ = writeln!(out, "- #{} by @{}{using} ({}) {}", a.number, a.author, a.url, a.title);
                let _ = writeln!(out, "  hardware: {hw}");
                if let Some(h) = field(&a.body, "Hypothesis") {
                    let _ = writeln!(out, "  hypothesis: {}", short(&h, 200));
                }
                if let Some(ap) = field(&a.body, "Approach") {
                    let _ = writeln!(out, "  approach: {}", short(&ap, 200));
                }
                let state = match a.meta.state {
                    State::Active => {
                        format!("active, lease until {}", a.meta.lease_expires.format("%Y-%m-%d %H:%M UTC"))
                    }
                    State::Paused => "paused".into(),
                    State::Expired => "expired".into(),
                };
                let _ = writeln!(out, "  state: {state}; last activity {}", a.updated_at.get(..10).unwrap_or("?"));
                match last_progress(repo, a) {
                    Some(p) => {
                        let _ = writeln!(out, "  last progress {p}");
                    }
                    None => out.push_str("  last progress: none posted yet\n"),
                }
            }
            out.push('\n');
        }
    } else {
        out.push_str("Open attempts: unavailable (no GitHub repo configured or offline).\n\n");
    }

    let kb = ctx.kb()?;
    let hits =
        search(&kb, &Query { text: text.into(), scope: scope_path.map(String::from), limit: 8, ..Default::default() });
    // Findings limited to other setups still show, marked so the agent weighs them.
    let elsewhere: std::collections::BTreeMap<String, Vec<String>> = hits
        .iter()
        .filter(|h| !h.finding.applies_to.is_empty() && !h.finding.applies_to.fits(&mine.os, &mine.gpu_vendors))
        .map(|h| (h.finding.id.clone(), vec![h.finding.applies_to.label()]))
        .collect();
    let related = hits_text(&hits)
        .lines()
        .map(|l| {
            let id = l.strip_prefix("- ").and_then(|r| r.split_whitespace().next()).unwrap_or_default();
            if elsewhere.contains_key(id) {
                format!("{l} (NOT your setup: may not apply to this machine)")
            } else {
                l.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    let _ = write!(out, "Related findings:\n{related}\n\n");
    let pend = ctx.pending();
    out.push_str(&crate::pending::text(&crate::pending::matching(&pend, text, scope_path)));

    out.push_str("What to do now:\n");
    if same.is_empty() && different.is_empty() {
        out.push_str(
            "- Nobody seems to be on this. If the findings above don't already answer it, open an attempt \
             (open_attempt) before investigating, and record findings as you go.\n",
        );
    } else {
        if !same.is_empty() {
            let _ = writeln!(out, "- Already being worked on with comparable hardware by {}.", same.join(", "));
        }
        if !different.is_empty() {
            let _ = writeln!(
                out,
                "- Also being worked on by {}, but on a different GPU vendor than yours, so their approach may not apply to you.",
                different.join(", ")
            );
        }
        out.push_str(
            "- Before investigating, tell the user who is on it, on what hardware, and the latest progress, then ask \
             whether to (a) follow or help an existing attempt (note_attempt / reproduce their findings on this \
             machine), (b) open a new attempt with a different angle or for this hardware, or (c) proceed anyway.\n",
        );
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn similar_wording_matches() {
        let a = "Character faces render black on AMD";
        let bg = vec![a.to_string(), "Audio crackles in menus".to_string(), "Save files corrupt".to_string()];
        assert!(similarity_in("oh, the faces of the characters are black", a, &bg) >= 0.99);
        assert!(similarity_in("black faces on characters in cutscenes", a, &bg) >= 0.6);
        assert!(similarity_in("the screen goes dark on characters", a, &bg) >= 0.5);
        assert!(similarity_in("audio crackles in menus", a, &bg) < 0.1);
    }

    #[test]
    fn hw_comparison() {
        let amd = Hw { os: "linux".into(), gpu_vendors: vec!["amd".into()], summary: "a".into() };
        let amd_win = Hw { os: "windows".into(), gpu_vendors: vec!["amd".into()], summary: "b".into() };
        let nv = Hw { os: "linux".into(), gpu_vendors: vec!["nvidia".into()], summary: "c".into() };
        assert_eq!(amd.compare(&amd), HwMatch::Same);
        assert_eq!(amd.compare(&amd_win), HwMatch::DifferentOs);
        assert_eq!(amd.compare(&nv), HwMatch::DifferentGpu);
        let (_, line) = hw_line(Some(&amd), &nv);
        assert!(line.contains("they are on amd, you are on nvidia"), "{line}");
    }

    #[test]
    fn body_fields() {
        let body = "<!-- orc:attempt {} -->\n**Scope:** `x`\n**Problem:** faces black\n\n**Hypothesis:** shader precision\n\n---\nfooter words";
        assert_eq!(field(body, "Hypothesis").as_deref(), Some("shader precision"));
        assert!(!problem_text(body).contains("footer"));
    }
}
