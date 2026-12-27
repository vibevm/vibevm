#![deny(unsafe_code)]
use crate::commands::tg_i18n::UiLang;
use crate::commands::tree::tui::theme::{Role, Theme};
use ratatui_core::style::Style;
use vibe_agents::{AgentStatusRecord, AttentionState as State};
use vibe_wt::cards::{Agent, Rank, representative};

#[derive(Default)]
pub(crate) struct Candidates {
    live: Vec<Agent>,
    creator: Option<Agent>,
}

// Only structured role or identity prefixes count, never free-form messages.
fn tagged(row: &AgentStatusRecord, tag: &str) -> bool {
    [
        row.lead.details.agent_type.as_deref().unwrap_or_default(),
        &row.owner.id.0,
        &row.owner.launch_token,
    ]
    .iter()
    .any(|id| {
        *id == tag
            || id
                .strip_prefix(tag)
                .is_some_and(|suffix| suffix.starts_with([':', '/', '-', '_']))
    })
}
impl Candidates {
    pub(crate) fn push(&mut self, row: &AgentStatusRecord, rows: &[AgentStatusRecord]) {
        if row.quarantine.is_some() {
            return;
        }
        let quiet = tagged(row, "placement")
            || tagged(row, "quiet-worker")
            || tagged(row, "quiet_worker")
            || tagged(row, "worker-quiet");
        let subagent = tagged(row, "subagent")
            || rows.iter().any(|parent| {
                parent.owner.workspace == row.owner.workspace
                    && parent.quarantine.is_none()
                    && parent
                        .lead
                        .details
                        .children
                        .iter()
                        .any(|child| child.id == row.owner.id.0)
            });
        let browser = tagged(row, "browser") || tagged(row, "waiting-page");
        let creating = tagged(row, "creating") || tagged(row, "creator");
        let (mark, rank) = if browser {
            if !tagged(row, "waiting-page")
                && !tagged(row, "browser-waiting")
                && row.attention_state != State::Asking
            {
                return;
            }
            ("browser", Rank::WaitingPage)
        } else {
            let Some(provider) = row.owner.provider else {
                return;
            };
            (
                provider.slug(),
                match row.attention_state {
                    State::Asking | State::Failed => Rank::Attention,
                    State::Review => Rank::Review,
                    State::Working => Rank::Working,
                    State::Unknown => Rank::Unknown,
                    State::Idle | State::Exited => Rank::Idle,
                },
            )
        };
        let mut agent = Agent {
            mark: mark.into(),
            quiet,
            subagent,
            rank,
            started: row.received_ms,
            finished: (row.outcome.is_some() && !row.lead.details.session_boundary)
                .then_some(row.received_ms),
        };
        if creating
            && !browser
            && !quiet
            && !subagent
            && self
                .creator
                .as_ref()
                .is_none_or(|old| old.started < agent.started)
        {
            agent.rank = Rank::Idle;
            self.creator = Some(agent.clone());
        }
        if !row.ended && !creating {
            self.live.push(agent);
        }
    }
    pub(crate) fn select(&self) -> Option<(&Agent, bool)> {
        representative(&self.live)
            .map(|a| (a, false))
            .or_else(|| self.creator.as_ref().map(|a| (a, true)))
    }
}

pub(crate) fn waiting(l: UiLang) -> &'static str {
    l.tr("Page waiting for response", "Страница ждёт ответа")
}
pub(crate) fn glyph(mark: &str) -> &'static str {
    match mark {
        "claude" => "✳",
        "codex" => "◇",
        "opencode" => "O",
        "qwen" => "Q",
        "hermes" => "H",
        "pi" => "π",
        "agy" => "A",
        "browser" => "◎",
        _ => "·",
    }
}
pub(crate) fn style(theme: &Theme, creating: bool) -> Style {
    if creating {
        theme.dim()
    } else {
        theme.role_fg(Role::Iris)
    }
}

#[cfg(test)]
pub(crate) fn record(path: &str, tag: &str, state: State) -> AgentStatusRecord {
    let mut engine = vibe_agents::StatusEngine::default();
    engine.register(
        vibe_agents::PaneOwner {
            id: "a".repeat(64).into(),
            workspace: vibe_agents::WorkspaceRef {
                host: "local".into(),
                worktree_id: path.into(),
            },
            provider: Some(vibe_agents::Tier1Agent::Codex),
            pid: None,
            session_id: None,
            launch_token: "test".into(),
            structured: false,
            local: true,
        },
        1,
    );
    let mut row = engine.snapshot().rows.pop().unwrap();
    row.lead.details.agent_type = Some(tag.into());
    row.attention_state = state;
    row
}

#[test]
fn bilingual_worktree_marks_follow_live_inventory() {
    use super::{View, tests_views};
    let path = "repo/tree-000";
    for (lang, copy) in [
        (UiLang::En, "Page waiting for response"),
        (UiLang::Ru, "Страница ждёт ответа"),
    ] {
        let mut app = tests_views::app(1, false);
        app.lang = lang;
        app.worktree_prefs.default_view = View::List;
        let mut review = record(path, "lead", State::Review);
        review.owner.provider = Some(vibe_agents::Tier1Agent::Claude);
        let mut page = record(path, "browser", State::Asking);
        page.owner.provider = None;
        app.roster.snapshot.rows = vec![
            record(path, "quiet-worker", State::Asking),
            record(path, "subagent", State::Failed),
            review,
            page,
        ];
        let buf = tests_views::draw(&mut app, 150, 30);
        let text: String = buf.content.iter().map(|c| c.symbol()).collect();
        assert!(text.contains(copy) && text.contains('◎'), "{text}");
        app.roster.snapshot.rows.pop();
        let buf = tests_views::draw(&mut app, 150, 30);
        assert!(buf.content.iter().any(|c| c.symbol() == "✳"));
        app.roster.snapshot.rows = vec![record(path, "creating", State::Unknown)];
        let buf = tests_views::draw(&mut app, 150, 30);
        assert!(
            buf.content
                .iter()
                .any(|c| c.symbol() == "◇" && Some(c.fg) == app.theme.dim().fg)
        );
    }
}
