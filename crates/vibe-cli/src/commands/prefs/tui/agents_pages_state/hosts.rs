#![deny(unsafe_code)]
use super::*;
impl AgentsPagesState {
    pub(in super::super) fn host_name(&self, i: usize, l: UiLang) -> &str {
        self.hosts
            .get(i)
            .map(|host| host.name)
            .unwrap_or(l.tr("here", "здесь"))
    }
    pub(in super::super) fn health(&self, i: usize, l: UiLang) -> &'static str {
        use vibe_agents::remote::hosts::Health;
        let status = if i == 0 {
            Health::Available
        } else {
            Health::Disconnected
        };
        status.word(l == UiLang::Ru)
    }
}

#[test]
fn hosts_local_and_unconfirmed_health() {
    let state = AgentsPagesState::default();
    assert_eq!(state.health(0, UiLang::En), "available");
    assert_eq!(state.health(1, UiLang::En), "disconnected");
    assert_eq!(state.health(0, UiLang::Ru), "доступен");
    assert_eq!(state.health(1, UiLang::Ru), "отключён");
}
