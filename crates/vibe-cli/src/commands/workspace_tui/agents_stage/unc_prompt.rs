#![deny(unsafe_code)]
use super::*;
use vibe_agents::term::links::unc;

pub(super) fn normalize(host: &str) -> Option<String> {
    if host.eq_ignore_ascii_case("wsl$") {
        return Some("wsl$".into());
    }
    if let Some(ip) = host.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        return Some(ip.parse::<std::net::Ipv6Addr>().ok()?.to_string());
    }
    if let Ok(ip) = host.parse::<std::net::IpAddr>() {
        return Some(ip.to_string());
    }
    if host.len() > 253
        || host.bytes().all(|b| b.is_ascii_digit() || b == b'.')
        || !host.split('.').all(|label| {
            (1..=63).contains(&label.len())
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
    {
        return None;
    }
    Some(host.to_ascii_lowercase())
}

pub(super) fn network(raw: &str) -> bool {
    if let Some(drive) = raw.strip_prefix(r"\\?\")
        && drive
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphabetic)
        && drive.get(1..3) == Some(":\\")
    {
        return false;
    }
    raw.as_bytes()
        .get(..2)
        .is_some_and(|p| p.iter().all(|b| matches!(b, b'/' | b'\\')))
}

impl Stage {
    pub(super) fn check_share(&mut self, hit: &hint_mode::Hit, confirmed: bool) -> bool {
        if !network(&hit.raw) {
            return true;
        }
        let Some(host) = unc::host(&hit.raw).and_then(normalize) else {
            self.link = None;
            self.link_popup = false;
            self.unc = false;
            self.status = if self.ru {
                "Недопустимое имя сетевого узла"
            } else {
                "Invalid network host"
            }
            .into();
            return false;
        };
        if matches!(host.as_str(), "wsl$" | "wsl.localhost")
            || self.unc_session.contains(&host)
            || self
                .settings
                .unc_hosts
                .split([',', ' '])
                .filter_map(normalize)
                .any(|h| h == host)
        {
            return true;
        }
        if !confirmed {
            self.unc_choice = 0;
            self.preview = None;
            self.link = Some(hit.clone());
            self.link_popup = true;
            self.unc = true;
            self.normal_focus = Some(DangerModalState::new());
        }
        false
    }
}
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
                    && let Some(host) = unc::host(&hit.raw).and_then(normalize)
                {
                    if self.unc_choice == 2 {
                        if !self.settings.unc_hosts.is_empty() {
                            self.settings.unc_hosts.push_str(", ");
                        }
                        self.settings.unc_hosts.push_str(&host);
                        self.requests.push_back(Request::SaveSettings);
                    }
                    self.unc_session.push(host);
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
