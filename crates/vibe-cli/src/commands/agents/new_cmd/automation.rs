#![deny(unsafe_code)]
use super::*;
use std::{collections::BTreeMap, sync::Mutex};

#[derive(Debug, clap::Args)]
pub(super) struct Automation {
    #[arg(long, hide = true, require_equals = true)]
    extra_arg: Vec<String>,
    #[arg(long, hide = true)]
    reuse_session: Option<String>,
}

// The rule supplies no session locator. Only a successful launch by this host
// can associate a pane with this checkout and reviewed rule during this run.
type Key = (PathBuf, String, String);
static PANES: Mutex<BTreeMap<Key, String>> = Mutex::new(BTreeMap::new());
impl Automation {
    pub(super) fn apply(
        self,
        root: Option<&Path>,
        provider: Tier1Agent,
        request: &mut Request,
    ) -> Result<Option<Key>> {
        if self.extra_arg.is_empty() && self.reuse_session.is_none() {
            return Ok(None);
        }
        let root = root.ok_or_else(|| anyhow!("automation options require hosted launch"))?;
        request.user_args = self.extra_arg;
        let Some(rule) = self.reuse_session else {
            return Ok(None);
        };
        let key = (root.canonicalize()?, provider.slug().to_string(), rule);
        let previous = PANES
            .lock()
            .map_err(|_| anyhow!("session registry unavailable"))?
            .get(&key)
            .cloned();
        if let Some(id) = previous {
            let snapshot = super::super::status::State::open()?.engine.snapshot();
            if let Some(row) = snapshot.rows.iter().find(|r| {
                r.owner.id.0 == id
                    && r.owner.local
                    && r.owner.provider == Some(provider)
                    && r.quarantine.is_none()
                    && !r.restored_unconfirmed
                    && r.resume_retired != Some(true)
            }) {
                ensure!(row.ended, "automation session still active");
                if let Some(session) = &row.owner.session_id {
                    request.resume = Some(Resume {
                        session_key: if provider.slug() == "agy" {
                            "conversation_id"
                        } else {
                            "session_id"
                        }
                        .into(),
                        session_id: session.0.clone(),
                        owner_verified: true,
                        resume_in_launch_cwd: true,
                        ..Default::default()
                    });
                }
            }
        }
        Ok(Some(key))
    }
}
pub(super) fn remember(key: Option<Key>, row: &Value) {
    if let (Some(key), Some(id), Ok(mut panes)) = (key, row["id"].as_str(), PANES.lock()) {
        panes.insert(key, id.into());
    }
}

#[test]
fn automations_hosted_request() {
    use clap::{Args, FromArgMatches};
    let matches = Options::augment_args(clap::Command::new("new"))
        .try_get_matches_from([
            "new",
            "--agent",
            "codex",
            "--from",
            "HEAD",
            "--extra-arg=--model",
            "--extra-arg=two words",
            "--reuse-session=rule",
        ])
        .unwrap();
    let options = Options::from_arg_matches(&matches).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let mut request = Request {
        source: Source::parse(options.from.as_deref(), None),
        ..Default::default()
    };
    let key = options
        .automation
        .apply(Some(dir.path()), Tier1Agent::Codex, &mut request)
        .unwrap()
        .unwrap();
    assert_eq!(key.2, "rule");
    assert_eq!(request.user_args, ["--model", "two words"]);
    assert_eq!(
        request.source,
        Source::NewBranch {
            base: "HEAD".into()
        }
    );
    assert!(request.resume.is_none());
}
