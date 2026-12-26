#![deny(unsafe_code)]
use super::*;
impl Stage {
    pub(super) fn unc_key(&mut self, k: KeyEvent) {
        if k.kind != KeyEventKind::Press || !(k.modifiers - M::SHIFT).is_empty() {
            return;
        }
        match k.code {
            K::Char(c) if (if self.ru { "сС" } else { "cC" }).contains(c) => {
                if let Some(h) = &self.link {
                    self.copy_text(h.raw.clone());
                }
                return;
            }
            K::Tab | K::Right | K::BackTab | K::Left => {
                self.unc_choice = (self.unc_choice
                    + if matches!(k.code, K::Left | K::BackTab) {
                        2
                    } else {
                        1
                    })
                    % 3;
                self.normal_focus
                    .get_or_insert_with(DangerModalState::new)
                    .confirmed_selected = self.unc_choice == 1;
                return;
            }
            K::Enter if self.unc_choice != 0 => {
                if let Some(hit) = self.link.clone()
                    && self.valid(&hit.target)
                    && let Some(host) = vibe_agents::term::links::unc::host(&hit.raw)
                    && !host.is_empty()
                {
                    if self.unc_choice == 2 {
                        if !self.settings.unc_hosts.is_empty() {
                            self.settings.unc_hosts.push_str(", ");
                        }
                        self.settings.unc_hosts.push_str(&host.to_ascii_lowercase());
                        self.requests.push_back(Request::SaveSettings);
                    }
                    self.unc_session.push(host.to_ascii_lowercase());
                    self.open_hit(hit, true);
                }
            }
            K::Enter | K::Esc => (),
            _ => return,
        }
        self.unc = false;
        self.link_popup = false;
        self.normal_focus = None;
    }
}
