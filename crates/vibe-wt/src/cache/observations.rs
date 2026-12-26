#![deny(unsafe_code)]
//! Disposable view seeds. Review and CI share a slot so a torn refresh cannot pair different heads.
use super::{Cache, Family};
use crate::forge::{ci::Rollup, trackers::Issue, workflow::State};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ReviewObservation {
    pub number: u64,
    pub title: String,
    pub base: String,
    pub state: State,
    pub checks: Rollup,
    pub excerpt: String,
}
impl Cache {
    pub fn record_review(
        &self,
        repository: &str,
        branch: &str,
        now: u64,
        review: &ReviewObservation,
    ) -> bool {
        self.put(
            Family::PullRequest,
            &[repository.as_bytes(), branch.as_bytes()],
            now,
            review,
        )
    }
    pub fn review(
        &self,
        repository: &str,
        branch: &str,
        now: u64,
        closed_lifetime: u64,
    ) -> Option<(ReviewObservation, u64)> {
        let (r, age, _) = self.get::<ReviewObservation>(
            Family::PullRequest,
            &[repository.as_bytes(), branch.as_bytes()],
            now,
        )?;
        if matches!(r.state, State::Closed | State::Merged) && age >= closed_lifetime {
            return None;
        }
        (r.number > 0
            && !r.base.is_empty()
            && !r.title.is_empty()
            && matches!(r.checks.head.len(), 40 | 64)
            && r.checks.head.bytes().all(|b| b.is_ascii_hexdigit()))
        .then_some((r, age))
    }
    pub fn record_issue(&self, repository: &str, now: u64, issue: &Issue) -> bool {
        self.put(
            Family::Issue,
            &[repository.as_bytes(), issue.key.as_bytes()],
            now,
            issue,
        )
    }
    pub fn issue(&self, repository: &str, key: &str, now: u64) -> Option<Issue> {
        let (item, _, _) =
            self.get::<Issue>(Family::Issue, &[repository.as_bytes(), key.as_bytes()], now)?;
        (item.key == key && item.seed().is_ok()).then_some(item)
    }
}
