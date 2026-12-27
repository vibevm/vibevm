#![deny(unsafe_code)]
use super::{Forge, ForgeError, HttpTransport, Project, Route, oid, segment, transport};
use crate::env::resolve_forge_token;
use serde_json::Value;
pub(super) const V1: &str = "application/vnd.gitverse.object+json;version=1";
const ACTIONS: &str = "application/vnd.gitverse.object+json;version=latest";
pub(super) fn route(p: &Project, n: u32) -> Route {
    (
        None,
        vec![],
        format!("repos/{}/pulls/{n}", p.repo),
        "GITVERSE_TOKEN",
        V1,
    )
}
impl Project {
    fn gitverse(
        &self,
        offline: bool,
        http: &dyn HttpTransport,
        path: &str,
        accept: &str,
    ) -> Result<Value, ForgeError> {
        if offline {
            return Err(ForgeError::Offline);
        }
        if self.kind != Forge::GitVerse {
            return Err(ForgeError::Unavailable);
        }
        let token = resolve_forge_token("GITVERSE_TOKEN");
        transport::json(
            http,
            self.endpoint(&format!("repos/{}/{path}", self.repo))?,
            accept,
            token.as_ref(),
        )
    }
    /// Return review numbers for an open-reviews response; no remote strings escape.
    /// ```
    /// let _ = vibe_wt::forge::Project::open_reviews;
    /// ```
    pub fn open_reviews(
        &self,
        offline: bool,
        http: &dyn HttpTransport,
    ) -> Result<Vec<u32>, ForgeError> {
        let v = self.gitverse(offline, http, "pulls", V1)?;
        v.as_array()
            .ok_or(ForgeError::Invalid)?
            .iter()
            .map(|r| {
                r["number"]
                    .as_u64()
                    .and_then(|n| u32::try_from(n).ok())
                    .filter(|n| *n > 0)
                    .ok_or(ForgeError::Invalid)
            })
            .collect()
    }
    /// Query a named workflow. Return only recognized status for the exact requested commit.
    /// ```
    /// let _ = vibe_wt::forge::Project::workflow_status;
    /// ```
    pub fn workflow_status(
        &self,
        offline: bool,
        http: &dyn HttpTransport,
        workflow: &str,
        head: &str,
    ) -> Result<Option<&'static str>, ForgeError> {
        if offline {
            return Err(ForgeError::Offline);
        }
        if !segment(workflow) || !oid(head) {
            return Err(ForgeError::Invalid);
        }
        let v = self.gitverse(
            false,
            http,
            &format!("actions/workflows/{workflow}/runs"),
            ACTIONS,
        )?;
        let runs = v["workflow_runs"]
            .as_array()
            .or_else(|| v.as_array())
            .ok_or(ForgeError::Invalid)?;
        let Some(r) = runs
            .iter()
            .filter(|r| r["head_sha"].as_str() == Some(head))
            .max_by_key(|r| r["id"].as_u64().unwrap_or_default())
        else {
            return Ok(None);
        };
        Ok(match r["conclusion"].as_str().or(r["status"].as_str()) {
            Some("success") => Some("success"),
            Some("failure") => Some("failure"),
            Some("cancelled") => Some("cancelled"),
            Some("queued" | "in_progress") => Some("pending"),
            _ => None,
        })
    }
}

pub use super::gitea::{Scan, combined, status};
