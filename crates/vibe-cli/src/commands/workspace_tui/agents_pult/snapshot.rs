#![deny(unsafe_code)]
use super::*;
use std::{sync::Arc, time::Instant};

const MAX_CARDS: usize = 1000;
const MAX_LABEL: usize = 1024;
fn bounded(s: &str) -> bool {
    s.chars().nth(MAX_LABEL).is_none()
}
fn cap(s: &mut String) {
    if let Some((end, _)) = s.char_indices().nth(MAX_LABEL) {
        s.truncate(end);
    }
}
fn admit_card(r: &AgentStatusRecord) -> bool {
    let w = &r.owner.workspace;
    // Never truncate identity fields: two actions could target the same pane.
    [&r.owner.id.0, &w.host.0]
        .iter()
        .all(|s| bounded(s) && !s.trim().is_empty() && !s.chars().any(char::is_control))
        && bounded(&w.worktree_id)
}
fn normalize(r: &mut AgentStatusRecord) {
    let d = &mut r.lead.details;
    for value in [
        &mut d.prompt,
        &mut d.last_assistant_message,
        &mut d.interactive_prompt,
        &mut d.tool_input,
        &mut d.agent_type,
        &mut d.tool_name,
        &mut d.model,
    ]
    .into_iter()
    .flatten()
    {
        cap(value);
    }
    d.children.retain(|c| bounded(&c.id));
    for c in &mut d.children {
        if let Some(t) = &mut c.agent_type {
            cap(t)
        }
    }
    for cmd in &mut d.background_commands {
        cap(cmd);
    }
    if let Some(p) = &mut r.program_status {
        for s in [&mut p.message, &mut p.title].into_iter().flatten() {
            cap(s)
        }
    }
}
#[derive(Default)]
pub(super) struct Snapshot {
    rows: Arc<Vec<AgentStatusRecord>>,
    pub facets: BTreeMap<SetMember, CardInfo>,
    forge: Forge,
    refreshed: Option<Instant>,
}
#[derive(Default)]
struct Forge {
    // An ambiguous short repository name and branch must not guess a PR.
    branches: BTreeMap<(String, String), Option<(String, String)>>,
}
impl Forge {
    fn load() -> Option<Self> {
        use std::{fs, io::Read};
        let file = crate::commands::agents::state_dir()
            .ok()?
            .join("forge-tasks.json");
        let meta = fs::symlink_metadata(&file).ok()?;
        if !meta.is_file() || meta.len() > 4194304 {
            return None;
        }
        let mut bytes = vec![];
        fs::File::open(file)
            .ok()?
            .take(4194305)
            .read_to_end(&mut bytes)
            .ok()?;
        if bytes.len() > 4194304 {
            return None;
        }
        let items: Vec<serde_json::Value> = serde_json::from_slice(&bytes).ok()?;
        Some(Self::index(&items))
    }
    fn index(items: &[serde_json::Value]) -> Self {
        let mut cache = Self::default();
        for item in items {
            if !matches!(
                item["kind"].as_str(),
                Some("pr" | "mr" | "pull_request" | "merge_request")
            ) {
                continue;
            }
            let (Some(repo), Some(branch)) = (item["repo"].as_str(), item["branch"].as_str())
            else {
                continue;
            };
            if repo.is_empty() || branch.is_empty() || !bounded(repo) || !bounded(branch) {
                continue;
            }
            let Some(number) = item["number"]
                .as_u64()
                .or_else(|| item["key"].as_str()?.parse().ok())
                .filter(|n| *n > 0)
            else {
                continue;
            };
            let state = match item["state"].as_str() {
                Some(s @ ("merged" | "draft" | "closed" | "open")) => s,
                _ => "",
            };
            let key = (basename(repo).to_owned(), branch.to_owned());
            cache
                .branches
                .entry(key)
                .and_modify(|v| *v = None)
                .or_insert(Some((number.to_string(), state.into())));
        }
        cache
    }
}
fn basename(path: &str) -> &str {
    path.trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
}
fn pr_reference(text: &str) -> Option<String> {
    let raw = text
        .strip_prefix("pr:")
        .or_else(|| text.strip_prefix("pr/"))
        .or_else(|| text.strip_prefix("pr-"))
        .or_else(|| text.strip_prefix("refs/pull/"))?;
    let n = raw.split(['-', '/', ' ']).next()?.parse::<u64>().ok()?;
    (n > 0).then(|| n.to_string())
}
impl Pult {
    pub(super) fn admit(&mut self, incoming: &[AgentStatusRecord]) -> Arc<Vec<AgentStatusRecord>> {
        let cache = &mut self.desk_snapshot;
        if incoming.len() > MAX_CARDS {
            return cache.rows.clone();
        }
        if incoming != cache.rows.as_slice() {
            let mut ids = std::collections::BTreeSet::new();
            let mut rows = Vec::with_capacity(incoming.len());
            for row in incoming.iter().filter(|r| admit_card(r)) {
                if !ids.insert(SetMember::agent(row)) {
                    return cache.rows.clone();
                }
                let mut row = row.clone();
                normalize(&mut row);
                rows.push(row);
            }
            cache.rows = Arc::new(rows);
        }
        if cache.refreshed.is_none_or(|t| t.elapsed().as_secs() >= 5) {
            cache.forge = Forge::load().unwrap_or_default();
            cache.refreshed = Some(Instant::now());
        }
        cache.facets.clear();
        for row in cache.rows.iter() {
            let id = SetMember::agent(row);
            let session = self.stage.sessions.get(&id);
            let mut card = self.info.get(&id).cloned().unwrap_or_default();
            if card.branch.is_empty()
                && let Some(s) = session
            {
                card.branch.clone_from(&s.branch);
            }
            let tree = &row.owner.workspace.worktree_id;
            if card.repo.is_empty() {
                card.repo = basename(tree).into();
            }
            if card.status.is_empty() {
                card.status = format!("{:?}", row.attention_state).to_ascii_lowercase();
            }
            if card.pr.is_empty() {
                let key = (basename(&card.repo).to_owned(), card.branch.clone());
                if row.owner.local
                    && let Some(Some((number, state))) = cache.forge.branches.get(&key)
                {
                    card.pr = number.clone();
                    card.pr_state = state.clone();
                } else {
                    card.pr = pr_reference(&card.branch)
                        .or_else(|| pr_reference(&session?.title))
                        .or_else(|| pr_reference(tree))
                        .or_else(|| pr_reference(basename(tree)))
                        .unwrap_or_default();
                }
            }
            for field in [
                &mut card.name,
                &mut card.repo,
                &mut card.branch,
                &mut card.status,
                &mut card.pr,
                &mut card.pr_state,
                &mut card.changes,
                &mut card.extra,
            ] {
                cap(field);
            }
            cache.facets.insert(id, card);
        }
        cache.rows.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::rows;
    use super::*;
    #[test]
    fn live_facets_and_state_changes() {
        let mut p = Pult::default();
        let mut r = rows(2);
        r[0].owner.workspace.worktree_id = "/src/pr-123".into();
        r[0].attention_state = AttentionState::Working;
        let accepted = p.admit(&r);
        for (query, n) in [
            ("repo:PR-123 status:working pr:123", 1),
            ("статус:работает pr:123", 1),
            ("repo:work pr:none", 1),
            ("pr:124", 0),
            ("status:idle", 0),
        ] {
            p.query = query.into();
            assert_eq!(p.project(&accepted).total, n, "{query}");
        }
        r[0].attention_state = AttentionState::Idle;
        let accepted = p.admit(&r);
        assert_eq!(p.project(&accepted).total, 1);
    }
    #[test]
    fn local_review_matches_state_and_number() {
        let mut p = Pult::default();
        let r = rows(1);
        let id = SetMember::agent(&r[0]);
        p.stage.sync(&r);
        p.stage.sessions.entry(id).or_default().branch = "feature".into();
        p.desk_snapshot.forge = Forge::index(&[
            serde_json::json!({"kind":"pr","repo":"org/work","branch":"feature","number":12,"state":"merged"}),
        ]);
        p.desk_snapshot.refreshed = Some(Instant::now());
        let accepted = p.admit(&r);
        for (query, n) in [("repo:work pr:12", 1), ("pr:merged", 1), ("pr:open", 0)] {
            p.query = query.into();
            assert_eq!(p.project(&accepted).total, n, "{query}");
        }
    }
    #[test]
    fn invalid_envelopes_keep_previous_cards_and_bad_rows_are_skipped() {
        let mut p = Pult::default();
        let mut r = rows(1001);
        assert!(p.admit(&r).is_empty());
        assert_eq!(p.admit(&r[..1000]).len(), 1000);
        assert_eq!(p.admit(&r).len(), 1000);
        r[0].owner.id = "x".repeat(1025).into();
        r[1].lead.details.prompt = Some("ю".repeat(1025));
        let id = SetMember::agent(&r[1]);
        p.info.entry(id.clone()).or_default().name = "ю".repeat(1025);
        let accepted = p.admit(&r[..2]);
        assert_eq!(accepted.len(), 1);
        assert_eq!(
            accepted[0]
                .lead
                .details
                .prompt
                .as_ref()
                .unwrap()
                .chars()
                .count(),
            1024
        );
        assert_eq!(p.desk_snapshot.facets[&id].name.chars().count(), 1024);
        assert_eq!(p.admit(&[r[2].clone(), r[2].clone()]), accepted);
    }
}
