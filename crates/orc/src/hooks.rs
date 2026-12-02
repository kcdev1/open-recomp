//! Session hooks for Claude Code and Codex (both use SessionStart / Stop with
//! JSON on stdin and `hookSpecificOutput.additionalContext` on stdout). They
//! never fail the session: errors go to stderr and the hook exits 0.

use crate::attempts::{self, clean_ident};
use crate::context;
use crate::project::Ctx;
use crate::publish;
use crate::state::LocalState;
use chrono::Utc;
use serde_json::{json, Value};
use std::io::Read;
use std::path::PathBuf;

struct HookInput {
    cwd: PathBuf,
    agent: Option<String>,
    model: Option<String>,
    /// Claude Code sets this when the agent is already continuing because of a Stop hook.
    stop_hook_active: bool,
}

fn read_input(agent_flag: Option<String>) -> Option<HookInput> {
    let mut input = String::new();
    let _ = std::io::stdin().read_to_string(&mut input);
    let v: Value = serde_json::from_str(&input).unwrap_or(Value::Null);
    let cwd = v["cwd"].as_str().map(PathBuf::from).or_else(|| std::env::current_dir().ok())?;
    // Which agent is calling: explicit flag, else guess from where it keeps transcripts.
    let transcript = v["transcript_path"].as_str().unwrap_or_default();
    let guessed = if transcript.contains("/.codex/") || transcript.contains("\\.codex\\") {
        Some("codex")
    } else if transcript.contains("/.claude/") || transcript.contains("\\.claude\\") {
        Some("claude-code")
    } else {
        None
    };
    let model = v["model"].as_str().or_else(|| v["model"]["id"].as_str());
    Some(HookInput {
        cwd,
        agent: clean_ident(agent_flag.as_deref().or(guessed)),
        model: clean_ident(model),
        stop_hook_active: v["stop_hook_active"].as_bool().unwrap_or(false),
    })
}

/// Cut to `max` characters on a line boundary, saying so.
pub fn limit(text: String, max: Option<usize>) -> String {
    let Some(max) = max else { return text };
    if text.chars().count() <= max {
        return text;
    }
    let note = "\n[truncated: run `orc context` or use the context_for tool for the rest]\n";
    let budget = max.saturating_sub(note.len());
    let mut out = String::new();
    for line in text.lines() {
        if out.chars().count() + line.chars().count() + 1 > budget {
            break;
        }
        out.push_str(line);
        out.push('\n');
    }
    out + note
}

/// SessionStart: remember which agent/model this session runs, then inject
/// verified knowledge and open attempts.
pub fn session_start(agent: Option<String>, max_chars: Option<usize>) {
    let Some(input) = read_input(agent) else { return };
    let cwd = input.cwd.to_string_lossy().to_string();
    let _ = LocalState::update(|s| s.record_session(&cwd, input.agent.clone(), input.model.clone()));
    let Ok(ctx) = Ctx::discover(&input.cwd) else { return };
    if let Err(e) = ctx.sync(false) {
        eprintln!("orc: sync failed, using cached knowledge: {e}");
    }
    let kb = match ctx.kb() {
        Ok(kb) => kb,
        Err(e) => return eprintln!("orc: {e}"),
    };
    let attempts = ctx.repo().ok().and_then(|r| attempts::list(r).ok());
    let me = publish::login(&ctx).ok();
    let text =
        context::for_scope_with(&kb, &ctx.project.default_scope, attempts.as_deref(), me.as_deref(), &ctx.pending());
    let out = json!({
        "hookSpecificOutput": { "hookEventName": "SessionStart", "additionalContext": limit(text, max_chars) }
    });
    println!("{out}");
}

/// Stop: renew leases of attempts this machine is working on (hourly), and
/// once a day ask the agent to record progress on attempts gone quiet.
pub fn stop(agent: Option<String>) {
    let Some(input) = read_input(agent) else { return };
    let Ok(ctx) = Ctx::discover(&input.cwd) else { return };
    let Ok(repo) = ctx.repo() else { return };
    // Only Claude Code documents `decision: block` on Stop; others get the reminder in context.
    if input.agent.as_deref() == Some("claude-code") && !input.stop_hook_active {
        for (n, quiet) in LocalState::load().to_nudge(repo, Utc::now()) {
            let title = match attempts::get(repo, n) {
                Ok((a, v)) if v["state"] != "closed" => a.title,
                Ok(_) | Err(_) => {
                    // Closed or gone: stop tracking it.
                    let _ = LocalState::update(|s| s.untrack(repo, n));
                    continue;
                }
            };
            let _ = LocalState::update(|s| s.nudged(repo, n));
            let reason = format!(
                "open-recomp: your attempt #{n} ({}) has had no progress noted for {}h. Before finishing, post a \
                 one-line progress note (note_attempt) or, if you're done or it failed, close it with an outcome \
                 (close_attempt), then stop.",
                title.trim_start_matches("[attempt] "),
                quiet.num_hours()
            );
            println!("{}", json!({ "decision": "block", "reason": reason }));
            break;
        }
    }
    let due = LocalState::load().due(repo, Utc::now());
    if due.is_empty() {
        return;
    }
    let policy = ctx.kb().map(|kb| kb.policy).unwrap_or_default();
    for n in due {
        if let Err(e) = attempts::renew(repo, n, &policy, None) {
            eprintln!("orc: not renewing #{n}: {e}");
            let _ = LocalState::update(|s| s.untrack(repo, n));
        }
    }
}

/// Agent and model for the current directory, as seen by the last session-start hook.
pub fn current_session() -> (Option<String>, Option<String>) {
    let Ok(cwd) = std::env::current_dir() else { return (None, None) };
    let state = LocalState::load();
    match state.session_for(&cwd.to_string_lossy()) {
        Some(s) => (s.agent.clone(), s.model.clone()),
        None => (None, None),
    }
}

#[cfg(test)]
mod tests {
    use super::limit;

    #[test]
    fn limits_on_line_boundaries() {
        let text = (0..100).map(|i| format!("line {i}")).collect::<Vec<_>>().join("\n");
        let out = limit(text.clone(), Some(200));
        assert!(out.chars().count() <= 200, "{}", out.len());
        assert!(out.contains("line 0\n") && out.ends_with("for the rest]\n"));
        assert_eq!(limit(text.clone(), None), text);
    }
}
