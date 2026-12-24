#![deny(unsafe_code)]
use super::*;
use vibe_agents::AgentStatusRecord;
pub(super) type Names = std::collections::BTreeMap<SetMember, (String, String)>;
pub(super) fn names(p: &Pult) -> Names {
    p.stage
        .sessions
        .keys()
        .map(|id| (id.clone(), (p.stage.title(id).into(), p.stage.worktree(id))))
        .collect()
}
pub(super) fn identity_placement(r: &AgentStatusRecord) -> Placement {
    Placement {
        tab: r.owner.id.0.clone(),
        created_ms: r.state_started_ms,
        ..Default::default()
    }
}
pub(super) fn placement(r: &AgentStatusRecord, names: &Names) -> Placement {
    let (title, branch) = names.get(&SetMember::agent(r)).cloned().unwrap_or_else(|| {
        (
            r.owner.provider.map_or("—", |p| p.display_name()).into(),
            agents_stage::tree_label(std::path::Path::new(&r.owner.workspace.worktree_id)),
        )
    });
    Placement {
        title: if branch.is_empty() {
            title
        } else {
            format!("{title} · {branch}")
        },
        branch,
        ..identity_placement(r)
    }
}
#[test]
fn arrows() {
    let mut b = Buffer::empty(Rect::new(0, 0, 20, 1));
    b.set_string(
        0,
        0,
        "Кол. 5→3 · A ← B ↑ ↓",
        ratatui_core::style::Style::default(),
    );
    ascii_chrome(&mut b);
    assert_eq!(
        b.content
            .iter()
            .map(|c| c.symbol())
            .collect::<String>()
            .trim(),
        "Кол. 5>3 - A < B ^ v"
    );
}
#[test]
fn named_placement() {
    let mut app = WorkspaceApp::new(Screen::Agents, None, std::env::temp_dir(), None, true);
    let r = &mut app.roster;
    let mut engine = vibe_agents::StatusEngine::default();
    engine.register(
        vibe_agents::PaneOwner {
            id: "a".repeat(64).into(),
            workspace: vibe_agents::WorkspaceRef {
                host: "local".into(),
                worktree_id: "main".into(),
            },
            provider: None,
            pid: None,
            session_id: None,
            launch_token: "test".into(),
            structured: false,
            local: true,
        },
        1,
    );
    r.snapshot = engine.snapshot();
    r.pult.stage.sync(&r.snapshot.rows);
    r.pult.stage.sessions.values_mut().next().unwrap().title = "Build".into();
    let p = placement(&r.snapshot.rows[0], &names(&r.pult));
    assert_eq!((p.title, p.branch), ("Build · main".into(), "main".into()));
}

#[test]
fn text_and_hints() {
    for (lang, keys) in [(UiLang::Ru, "Вверх/Вниз"), (UiLang::En, "Up/Down")] {
        assert_eq!(display_text("Tab →", true, lang), "Tab >");
        assert_eq!(display_text("← → ↑ ↓", true, lang), "< > ^ v");
        assert_eq!(
            display_text(lang.tr("Up/Down", "Вверх/Вниз"), true, lang),
            keys
        );
    }
}
