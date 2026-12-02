//! Local keyword search. The whole knowledge base is small enough (thousands
//! of findings) to score in memory on every query.

use crate::{scope, Finding, Kb, Status};

#[derive(Debug, Clone, Default)]
pub struct Query {
    pub text: String,
    /// Only findings whose scope is related to this one (ancestor, same, descendant).
    pub scope: Option<String>,
    /// Only these statuses. Empty means everything except retracted.
    pub statuses: Vec<Status>,
    pub limit: usize,
}

#[derive(Debug, Clone)]
pub struct Hit<'a> {
    pub finding: &'a Finding,
    pub score: f64,
    /// Depends on a disputed, retracted or quarantined finding.
    pub suspect: bool,
}

pub fn search<'a>(kb: &'a Kb, q: &Query) -> Vec<Hit<'a>> {
    let mut terms = crate::text::terms(&q.text);
    terms.sort();
    terms.dedup();
    let suspects = kb.suspects();
    let mut hits: Vec<Hit> = kb
        .visible()
        .filter(|f| match q.statuses.is_empty() {
            true => f.status != Status::Retracted,
            false => q.statuses.contains(&f.status),
        })
        .filter(|f| q.scope.as_deref().is_none_or(|s| scope::related(&f.scope, s)))
        .filter_map(|f| {
            let score = if terms.is_empty() { 1.0 } else { score(f, &terms) };
            (score > 0.0).then(|| {
                let suspect = suspects.contains(&f.id);
                let boost = match f.status {
                    Status::Verified => 1.5,
                    Status::Reproduced => 1.2,
                    Status::Proposed => 1.0,
                    Status::Disputed => 0.5,
                    Status::Retracted => 0.2,
                } * if suspect { 0.5 } else { 1.0 };
                Hit { finding: f, score: score * boost, suspect }
            })
        })
        .collect();
    hits.sort_by(|a, b| b.score.total_cmp(&a.score).then_with(|| b.finding.created.cmp(&a.finding.created)));
    hits.truncate(if q.limit == 0 { 20 } else { q.limit });
    hits
}

fn score(f: &Finding, terms: &[String]) -> f64 {
    use crate::text::{closeness, terms as norm};
    let fields: [(f64, Vec<String>); 6] = [
        (3.0, norm(&f.subject)),
        (2.0, norm(&f.claim)),
        (2.0, norm(&f.scope)),
        (1.0, norm(&f.kind.to_string())),
        (1.0, norm(&f.body)),
        (3.0, tokens(&f.id)),
    ];
    let mut total = 0.0;
    let mut matched = 0;
    for t in terms {
        let mut best: f64 = 0.0;
        for (w, toks) in &fields {
            let c = toks.iter().map(|x| closeness(t, x)).fold(0.0, f64::max);
            best = best.max(w * c);
        }
        if best > 0.0 {
            matched += 1;
        }
        total += best;
    }
    // Reward matching more of the query, not just one term many times.
    total * (matched as f64 / terms.len() as f64)
}

pub use crate::text::STOPWORDS;

/// Lowercase alphanumeric words, plus hex addresses kept whole (`0x8201a4f0`).
pub fn tokens(s: &str) -> Vec<String> {
    s.split(|c: char| !(c.is_alphanumeric() || c == '_')).filter(|w| !w.is_empty()).map(|w| w.to_lowercase()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::finding::tests::sample;
    use crate::source::MemSource;
    use crate::FINDINGS_DIR;

    fn kb() -> Kb {
        let mut src = MemSource::default();
        let mut a = sample();
        a.id = "F-000000000a".into();
        let mut b = sample();
        b.id = "F-000000000b".into();
        b.scope = "platform/ps2".into();
        b.subject = "VU1 microcode upload".into();
        b.claim = "Uploads happen through VIF1 DIRECT".into();
        b.status = Status::Verified;
        b.reproductions.push(crate::Reproduction {
            github: "bob".into(),
            result: crate::ReproResult::Reproduced,
            date: "2026-11-27T00:00:00Z".into(),
            env: None,
            notes: None,
            evidence: vec![],
        });
        let mut c = sample();
        c.id = "F-000000000c".into();
        c.status = Status::Retracted;
        for f in [&a, &b, &c] {
            src.put(&format!("{FINDINGS_DIR}/{}.md", f.id), &f.render());
        }
        Kb::load(&src)
    }

    #[test]
    fn finds_by_subject_and_scope() {
        let kb = kb();
        let hits = search(&kb, &Query { text: "untiling pitch".into(), ..Default::default() });
        assert_eq!(hits.len(), 1, "retracted excluded");
        assert_eq!(hits[0].finding.id, "F-000000000a");

        let hits =
            search(&kb, &Query { text: "microcode".into(), scope: Some("platform/x360".into()), ..Default::default() });
        assert!(hits.is_empty());
        let hits = search(&kb, &Query { text: "micro".into(), ..Default::default() });
        assert_eq!(hits[0].finding.id, "F-000000000b", "prefix match");
    }

    #[test]
    fn stopwords_do_not_match() {
        let kb = kb();
        let hits = search(&kb, &Query { text: "oh, the of the are when it is".into(), ..Default::default() });
        // Only stopwords: an empty query lists everything instead of matching on noise.
        assert_eq!(hits.len(), kb.visible().filter(|f| f.status != Status::Retracted).count());
        let hits =
            search(&kb, &Query { text: "oh, the faces of the characters are black".into(), ..Default::default() });
        assert_eq!(hits.len(), 1, "matches the finding about faces, not via stopwords");
    }

    #[test]
    fn status_filter_and_empty_query() {
        let kb = kb();
        let hits = search(&kb, &Query { statuses: vec![Status::Verified], ..Default::default() });
        assert_eq!(hits.len(), 1);
        let all = search(&kb, &Query { statuses: vec![Status::Retracted], ..Default::default() });
        assert_eq!(all[0].finding.id, "F-000000000c");
    }
}
