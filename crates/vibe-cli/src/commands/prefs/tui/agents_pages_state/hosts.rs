#![deny(unsafe_code)]
use super::*;
impl AgentsPagesState {
    pub(in super::super) fn host_name(&self, i: usize, l: UiLang) -> &str {
        i.checked_sub(1)
            .and_then(|i| self.draft.ssh_hosts.get(i))
            .map(String::as_str)
            .unwrap_or(l.tr("here", "здесь"))
    }
    pub(in super::super) fn health(&self, i: usize, l: UiLang) -> &'static str {
        use vibe_agents::remote::hosts::Health;
        let status = if i == 0 {
            Health::Online
        } else {
            Health::Offline
        };
        status.word(l == UiLang::Ru)
    }
}
