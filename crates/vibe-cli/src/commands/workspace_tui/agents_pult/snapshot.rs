#![deny(unsafe_code)]
use super::*;
use std::{sync::Arc, time::Instant};

const MAX_CARDS: usize = 1000;
const MAX_LABEL: usize = 1024;
fn bounded(s: &str) -> bool {
    s.chars().nth(MAX_LABEL).is_none()
}
fn display_ok(s: &str) -> bool {
    bounded(s)
        && !s
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
}
fn valid_details(r: &AgentStatusRecord) -> bool {
    let d = &r.lead.details;
    [
        &d.prompt,
        &d.last_assistant_message,
        &d.interactive_prompt,
        &d.tool_input,
        &d.agent_type,
        &d.tool_name,
        &d.model,
    ]
    .into_iter()
    .flatten()
    .all(|s| display_ok(s))
        && d.children
            .iter()
            .all(|c| display_ok(&c.id) && c.agent_type.as_deref().is_none_or(display_ok))
        && d.background_commands.iter().all(|s| display_ok(s))
        && r.program_status.as_ref().is_none_or(|p| {
            [&p.message, &p.title]
                .into_iter()
                .flatten()
                .all(|s| display_ok(s))
        })
}
#[derive(Default)]
pub(super) struct Snapshot {
    rows: Arc<Vec<AgentStatusRecord>>,
    pub dropped_cards: usize,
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
        // Validate every identity before dropping any card or replacing cached facets.
        let mut ids = std::collections::BTreeSet::new();
        for row in incoming {
            let w = &row.owner.workspace;
            if [&row.owner.id.0, &w.host.0, &w.worktree_id]
                .iter()
                .any(|s| s.chars().any(char::is_control))
                || !ids.insert(SetMember::agent(row))
            {
                return cache.rows.clone();
            }
        }
        if cache.refreshed.is_none_or(|t| t.elapsed().as_secs() >= 5) {
            cache.forge = Forge::load().unwrap_or_default();
            cache.refreshed = Some(Instant::now());
        }
        cache.facets.clear();
        let mut rows = Vec::with_capacity(incoming.len());
        for row in incoming {
            let w = &row.owner.workspace;
            if [&row.owner.id.0, &w.host.0]
                .iter()
                .any(|s| !bounded(s) || s.trim().is_empty())
                || !bounded(&w.worktree_id)
                || !valid_details(row)
            {
                continue;
            }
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
            if [
                &card.name,
                &card.repo,
                &card.branch,
                &card.status,
                &card.pr,
                &card.pr_state,
                &card.changes,
                &card.extra,
            ]
            .iter()
            .all(|s| display_ok(s))
            {
                cache.facets.insert(id, card);
                rows.push(row);
            }
        }
        if rows.len() != cache.rows.len()
            || rows.iter().zip(cache.rows.iter()).any(|(a, b)| *a != b)
        {
            cache.rows = Arc::new(rows.iter().copied().cloned().collect());
        }
        let label = if self.stage.ru {
            "Пропущено карточек"
        } else {
            "Dropped cards"
        };
        let count = incoming.len() - rows.len();
        if self.stage.status.is_empty()
            || self.stage.status == format!("{label}: {}", cache.dropped_cards)
        {
            self.stage.status = if count == 0 {
                String::new()
            } else {
                format!("{label}: {count}")
            };
        }
        cache.dropped_cards = count;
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
        r.truncate(5);
        r[0].lead.details.prompt = Some("ю".repeat(1024));
        r[1].lead.details.prompt = Some("ю".repeat(1025));
        p.info.entry(SetMember::agent(&r[2])).or_default().name = "x".repeat(1025);
        r[3].lead.details.model = Some("bad\0label".into());
        let accepted = p.admit(&r);
        assert_eq!(accepted.as_slice(), &[r[0].clone(), r[4].clone()]);
        assert_eq!(p.desk_snapshot.dropped_cards, 3);
        assert_eq!(p.stage.status, "Dropped cards: 3");
        assert_eq!(p.desk_snapshot.facets.len(), 2);
        assert!(Arc::ptr_eq(
            &p.admit(&[r[1].clone(), r[1].clone()]),
            &accepted
        ));
        r[1].owner.id = "bad\nid".into();
        assert!(Arc::ptr_eq(&p.admit(&r[..2]), &accepted));
        assert_eq!(p.desk_snapshot.dropped_cards, 3);
        p.admit(&accepted);
        assert_eq!(p.desk_snapshot.dropped_cards, 0);
        assert!(p.stage.status.is_empty());
    }
}
