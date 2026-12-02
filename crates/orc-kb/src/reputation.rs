//! Reputation: a simple, explainable score per GitHub login, computed from
//! the knowledge base itself (nothing is stored). It decides when someone's
//! changes may merge without a maintainer and is shown on the dashboard.

use crate::{Kb, ReproResult, Status};
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Rep {
    pub login: String,
    pub findings: usize,
    pub verified: usize,
    pub reproduced: usize,
    pub disputed: usize,
    pub retracted: usize,
    /// Reproductions and disputes this person gave on others' findings.
    pub reviews_given: usize,
    pub quarantined: bool,
    pub score: i64,
}

impl Rep {
    /// Contributions that count toward trust.
    pub fn contributions(&self) -> usize {
        self.findings - self.retracted + self.reviews_given
    }
}

/// Points: +3 per verified finding, +1 per reproduced one, +1 per review
/// given; -2 per disputed finding, -3 per retracted one.
pub fn reputation(kb: &Kb) -> BTreeMap<String, Rep> {
    let mut out: BTreeMap<String, Rep> = BTreeMap::new();
    let entry = |out: &mut BTreeMap<String, Rep>, login: &str| -> String {
        let k = login.to_ascii_lowercase();
        out.entry(k.clone()).or_insert_with(|| Rep { login: login.to_string(), ..Default::default() });
        k
    };
    for (_, f) in kb.findings.values() {
        let k = entry(&mut out, &f.author.github);
        let r = out.get_mut(&k).expect("inserted");
        r.findings += 1;
        match f.status {
            Status::Verified => r.verified += 1,
            Status::Reproduced => r.reproduced += 1,
            Status::Disputed => r.disputed += 1,
            Status::Retracted => r.retracted += 1,
            Status::Proposed => {}
        }
        for rep in &f.reproductions {
            if rep.github.eq_ignore_ascii_case(&f.author.github) {
                continue;
            }
            let k = entry(&mut out, &rep.github);
            out.get_mut(&k).expect("inserted").reviews_given +=
                usize::from(rep.result == ReproResult::Reproduced || rep.result == ReproResult::NotReproduced);
        }
        for d in &f.disputes {
            let k = entry(&mut out, &d.github);
            out.get_mut(&k).expect("inserted").reviews_given += 1;
        }
    }
    for r in out.values_mut() {
        r.quarantined = kb.moderation.quarantined_users.iter().any(|u| u.eq_ignore_ascii_case(&r.login));
        r.score = 3 * r.verified as i64 + r.reproduced as i64 + r.reviews_given as i64
            - 2 * r.disputed as i64
            - 3 * r.retracted as i64;
    }
    out
}

pub fn of(kb: &Kb, login: &str) -> Rep {
    reputation(kb).remove(&login.to_ascii_lowercase()).unwrap_or(Rep { login: login.to_string(), ..Default::default() })
}
