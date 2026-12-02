//! Per-machine state: which attempts this machine is working on, so the Stop
//! hook can renew their leases. A machine with no running agent runs no
//! hooks, so its leases run out on their own.

use crate::project::state_dir;
use anyhow::Result;
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Leases are renewed at most this often.
pub const RENEW_EVERY: Duration = Duration::hours(1);

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct LocalState {
    /// "owner/repo#123" -> tracking info
    #[serde(default)]
    pub attempts: BTreeMap<String, Tracked>,
    /// Working directory -> agent and model seen by the last session-start hook there.
    #[serde(default)]
    pub sessions: BTreeMap<String, SessionInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionInfo {
    pub agent: Option<String>,
    pub model: Option<String>,
    pub at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Tracked {
    pub last_renew: DateTime<Utc>,
    /// Last real work on it from this machine: opened, progress note, finding.
    #[serde(default)]
    pub last_activity: Option<DateTime<Utc>>,
    /// Last time the agent was asked to post progress or close it.
    #[serde(default)]
    pub last_nudge: Option<DateTime<Utc>>,
}

/// Ask for progress after this long without activity, at most once a day.
pub const NUDGE_AFTER: Duration = Duration::hours(6);
pub const NUDGE_EVERY: Duration = Duration::hours(24);

fn key(repo: &str, n: u64) -> String {
    format!("{repo}#{n}")
}

impl LocalState {
    fn path() -> std::path::PathBuf {
        state_dir().join("state.json")
    }

    pub fn load() -> LocalState {
        std::fs::read_to_string(Self::path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    pub fn update(f: impl FnOnce(&mut LocalState)) -> Result<()> {
        let mut s = Self::load();
        f(&mut s);
        let p = Self::path();
        std::fs::create_dir_all(p.parent().expect("has parent"))?;
        let tmp = p.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(&s)?)?;
        std::fs::rename(tmp, p)?;
        Ok(())
    }

    /// Lease renewed (keeps the activity history).
    pub fn track(&mut self, repo: &str, n: u64) {
        let now = Utc::now();
        self.attempts.entry(key(repo, n)).and_modify(|t| t.last_renew = now).or_insert(Tracked {
            last_renew: now,
            last_activity: Some(now),
            last_nudge: None,
        });
    }

    /// Real work happened on the attempt.
    pub fn active(&mut self, repo: &str, n: u64) {
        let now = Utc::now();
        let t = self.attempts.entry(key(repo, n)).or_insert(Tracked {
            last_renew: now - RENEW_EVERY,
            last_activity: None,
            last_nudge: None,
        });
        t.last_activity = Some(now);
    }

    /// Attempts quiet for NUDGE_AFTER and not nudged in NUDGE_EVERY.
    pub fn to_nudge(&self, repo: &str, now: DateTime<Utc>) -> Vec<(u64, Duration)> {
        let prefix = format!("{repo}#");
        self.attempts
            .iter()
            .filter_map(|(k, t)| {
                let n: u64 = k.strip_prefix(&prefix)?.parse().ok()?;
                let quiet = now - t.last_activity.unwrap_or(t.last_renew - NUDGE_AFTER);
                let nudged_recently = t.last_nudge.is_some_and(|x| now - x < NUDGE_EVERY);
                (quiet >= NUDGE_AFTER && !nudged_recently).then_some((n, quiet))
            })
            .collect()
    }

    pub fn nudged(&mut self, repo: &str, n: u64) {
        if let Some(t) = self.attempts.get_mut(&key(repo, n)) {
            t.last_nudge = Some(Utc::now());
        }
    }

    /// Activity on an attempt (a note, a finding) means this machine works on
    /// it: start tracking it (due for renewal at the next Stop hook).
    pub fn touch(&mut self, repo: &str, n: u64) {
        self.active(repo, n);
    }

    pub fn untrack(&mut self, repo: &str, n: u64) {
        self.attempts.remove(&key(repo, n));
    }

    pub fn record_session(&mut self, cwd: &str, agent: Option<String>, model: Option<String>) {
        let now = Utc::now();
        self.sessions.retain(|_, s| now - s.at < Duration::days(7));
        self.sessions.insert(cwd.to_string(), SessionInfo { agent, model, at: now });
    }

    /// The most recent session (last 24 h) in `cwd` or a directory containing it or inside it.
    pub fn session_for(&self, cwd: &str) -> Option<&SessionInfo> {
        let related = |k: &str| k == cwd || cwd.starts_with(&format!("{k}/")) || k.starts_with(&format!("{cwd}/"));
        self.sessions
            .iter()
            .filter(|(k, s)| related(k) && Utc::now() - s.at < Duration::hours(24))
            .max_by_key(|(_, s)| s.at)
            .map(|(_, s)| s)
    }

    pub fn due(&self, repo: &str, now: DateTime<Utc>) -> Vec<u64> {
        let prefix = format!("{repo}#");
        self.attempts
            .iter()
            .filter(|(_, t)| now - t.last_renew >= RENEW_EVERY)
            .filter_map(|(k, _)| k.strip_prefix(&prefix)?.parse().ok())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn due_after_an_hour() {
        let mut s = LocalState::default();
        s.track("o/r", 1);
        s.track("o/other", 2);
        let now = Utc::now();
        assert!(s.due("o/r", now).is_empty());
        assert_eq!(s.due("o/r", now + Duration::minutes(61)), vec![1]);
        // Activity and nudges.
        let later = now + Duration::hours(7);
        assert_eq!(s.to_nudge("o/r", later).len(), 1, "quiet for 7h after opening");
        s.nudged("o/r", 1);
        assert!(s.to_nudge("o/r", later).is_empty(), "only once a day");
        s.active("o/r", 1);
        assert!(s.to_nudge("o/r", Utc::now() + Duration::hours(1)).is_empty(), "fresh activity resets the clock");
        s.track("o/r", 1);
        assert!(s.attempts["o/r#1"].last_activity.is_some(), "renewal keeps activity");
        s.record_session("/w/game", Some("codex".into()), Some("gpt-5-codex".into()));
        assert_eq!(s.session_for("/w/game/src").unwrap().model.as_deref(), Some("gpt-5-codex"));
        assert!(s.session_for("/w/other").is_none());
        s.untrack("o/r", 1);
        assert!(s.due("o/r", now + Duration::days(1)).is_empty());
    }
}
