#![deny(unsafe_code)]
use super::*;
#[test]
fn bot_gate_hides_only_bot_pins_and_preserves_membership() {
    crate::commands::workspace_tui::prefs_effects_tests::World::run(|w| {
        let mut p = Pult::default();
        let mut rows = super::super::tests::rows(1);
        rows[0].lead.details.agent_type = Some("bot".into());
        rows[0].owner.workspace.worktree_id = w.0.display().to_string();
        let chat = |id: &str| {
            SetMember::Chat(HostQualifiedId {
                host: "local".into(),
                id: id.into(),
            })
        };
        let pins = [
            SetMember::agent(&rows[0]),
            chat("bot:demo"),
            chat("ordinary"),
        ];
        for pin in &pins {
            p.sets.add(PINNED, pin.clone()).unwrap();
        }
        w.set("bots.enabled", false);
        assert_eq!(p.sync(&rows), [chat("ordinary")]);
        w.set("bots.enabled", true);
        assert_eq!(p.sync(&rows), pins);
    });
}
