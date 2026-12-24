#![deny(unsafe_code)]
use super::{hint_mode::Hit, *};
use vibe_agents::term::links::{safety, unc};
impl Hit {
    pub fn web(&self) -> bool {
        self.raw.starts_with("https://") || self.raw.starts_with("http://")
    }
}
impl Stage {
    pub(super) fn open_hit(&mut self, hit: Hit, confirmed: bool) {
        if !self.valid(&hit.target) {
            return;
        }
        if !confirmed && unc::host(&hit.raw).is_some() {
            self.preview = None;
            self.link = Some(hit);
            self.link_popup = true;
            self.unc = true;
            return;
        }
        let s = &self.sessions[&hit.target.0];
        if let Some(target) = links::resolve(&hit.raw, &s.cwd, &s.root, hit.slot) {
            if let links::Target::Editor { path, .. } = &target
                && !confirmed
                && safety::inspect(
                    path,
                    if s.root.as_os_str().is_empty() {
                        &s.cwd
                    } else {
                        &s.root
                    },
                ) == safety::Action::Reveal
            {
                self.status = if self.ru {
                    "Файл недоступен для открытия"
                } else {
                    "Cannot open this file"
                }
                .into();
                return;
            }
            if matches!(target, links::Target::Editor { .. })
                && let Some(term) = &s.terminal
                && let Ok(t) = term.lock()
            {
                let top = t.grid().history.len().saturating_sub(s.display.scroll);
                self.log_anchor = Some((hit.target.clone(), top));
            }
            self.requests.push_back(Request::Navigate(target));
        }
        self.link = None;
        self.link_popup = false;
        self.unc = false;
    }
    pub(super) fn menu_link(&mut self) {
        self.link_popup = self.link.is_some();
        self.unc = false;
        self.preview = None;
        let Some(hit) = &self.link else { return };
        if hit.web() {
            let raw = hit.raw.clone();
            let result = Arc::new(Mutex::new(None));
            self.preview = Some(result.clone());
            std::thread::spawn(move || {
                use vibe_net::{
                    preview::Previews,
                    proxy_policy::{Policy, Session},
                };
                let session = Arc::new(Session::default());
                if !session.apply(Policy::default(), |_| true) {
                    return;
                }
                let env = std::env::vars_os()
                    .filter_map(|(k, v)| {
                        let k = k.into_string().ok()?;
                        if !matches!(
                            k.to_ascii_lowercase().as_str(),
                            "https_proxy" | "http_proxy" | "no_proxy" | "all_proxy"
                        ) {
                            return None;
                        }
                        Some((k, v.into_string().ok()?))
                    })
                    .collect();
                if let Ok(url) = raw.parse()
                    && let Some(data) = Previews::new(session, env).page(url)
                    && let Ok(mut slot) = result.lock()
                {
                    *slot = Some(format!(
                        "{} · {} · {}",
                        data.title, data.site, data.description
                    ));
                }
            });
        }
    }
    pub(super) fn link_key(&mut self, k: KeyEvent) -> bool {
        if self.layout.rail {
            return false;
        }
        if k.code == K::Esc && self.link.is_some() {
            if self.link_popup {
                self.link_popup = false;
                self.unc = false;
            } else {
                self.link = None;
            }
            return true;
        }
        if self.unc {
            if k.code == K::Enter
                && k.kind == KeyEventKind::Press
                && let Some(h) = self.link.clone()
            {
                self.open_hit(h, true);
            }
            return true;
        }
        if matches!(k.code, K::Tab | K::BackTab) && (k.modifiers - M::SHIFT).is_empty() {
            let hits = self.hits(false);
            let n = hits.len();
            if n == 0 {
                return false;
            }
            let prev = k.code == K::BackTab || k.modifiers.contains(M::SHIFT);
            let i = self
                .link
                .as_ref()
                .and_then(|l| hits.iter().position(|h| (h.x, h.y) == (l.x, l.y)))
                .map(|i| (i + if prev { n - 1 } else { 1 }) % n)
                .unwrap_or(if prev { n - 1 } else { 0 });
            self.link = Some(hits[i].clone());
            if self.link_popup {
                self.menu_link();
            }
            return true;
        }
        let Some(h) = self.link.clone() else {
            return false;
        };
        match k.code {
            K::Right => self.menu_link(),
            K::Enter => {
                self.adjacent = k.modifiers.contains(M::ALT).then(|| h.target.clone());
                self.open_hit(h, false);
            }
            K::Char(c) if self.link_popup => {
                match c.to_lowercase().next().unwrap_or(c) {
                    'в' | 'd' => self.take_hit(h, false),
                    'ц' | 'w' => self.take_hit(h, true),
                    'к' | 'r' | 'c' => self.copy_text(h.raw),
                    'ф' | 'a' | 'ж' | ';' => {
                        if unc::host(&h.raw).is_some() {
                            self.open_hit(h, false);
                            return true;
                        }
                        if self.valid(&h.target) {
                            let s = &self.sessions[&h.target.0];
                            if let Some(links::Target::Editor { path, line, .. }) =
                                links::resolve(&h.raw, &s.cwd, &s.root, h.slot)
                            {
                                let root = if s.root.as_os_str().is_empty() {
                                    &s.cwd
                                } else {
                                    &s.root
                                };
                                if let Ok(path) = path.canonicalize()
                                    && let Ok(root) = root.canonicalize()
                                    && path.starts_with(&root)
                                {
                                    self.requests.push_back(if matches!(c, 'ж' | 'Ж' | ';') {
                                        Request::LineHistory(root, path, line)
                                    } else {
                                        Request::Reveal(path)
                                    });
                                }
                            }
                        }
                    }
                    _ => return true,
                }
                if !self.unc {
                    self.link = None;
                    self.link_popup = false;
                }
            }
            _ => return self.link_popup,
        }
        true
    }
}

#[cfg(test)]
mod panel_tests {
    use super::super::super::agents_pult::Pult;
    use super::*;
    use crate::commands::{
        tg_i18n::UiLang,
        tree::tui::theme::{PaletteName, Theme, Tier},
    };
    use ratatui_core::buffer::Buffer;
    fn fixture() -> Pult {
        let mut p = Pult::default();
        let id = Id::Agent(vibe_agents::sets::HostQualifiedId {
            host: "local".into(),
            id: "sample".into(),
        });
        let mut term = Terminal::new(60, 12, 10);
        term.feed(b"src/main.rs:88:5\r\n    https://example.org/guide");
        p.stage.sessions.insert(
            id.clone(),
            Session {
                shell: true,
                hosted: true,
                terminal: Some(Arc::new(Mutex::new(term))),
                ..Default::default()
            },
        );
        p.stage.layout.area = Rect::new(35, 1, 85, 32);
        p.stage.order.push(id.clone());
        p.stage.place(id, 1, false);
        p.stage.layout.rail = false;
        render(&mut p);
        p
    }
    fn render(p: &mut Pult) -> String {
        let r = Rect::new(0, 0, 120, 36);
        let mut b = Buffer::empty(r);
        p.render(
            &mut b,
            r,
            &Theme::new(PaletteName::RosePine, Tier::T0),
            UiLang::En,
            &[],
        );
        b.content.iter().map(|c| c.symbol()).collect()
    }
    #[test]
    fn switching_to_web_drops_file_rows() {
        let mut p = fixture();
        let hits = p.stage.hits(false);
        p.stage.link = Some(hits[0].clone());
        p.stage.menu_link();
        assert!(render(&mut p).contains("| Enter Open in editor "));
        p.stage.link = Some(hits[1].clone());
        let text = render(&mut p);
        assert!(text.contains("| Enter Open in browser "));
        assert!(!text.contains("Line history"));
    }
    #[test]
    fn composer_has_padded_edges() {
        let mut p = fixture();
        p.stage.compose(None);
        let text = render(&mut p);
        assert!(text.contains("| Message - F2"));
        assert!(text.contains("| To: "));
    }
    #[test]
    fn hints_reveal_full_target_and_use_blank_prefix() {
        let mut p = fixture();
        p.stage.hint_key(KeyEvent::new(K::Char(';'), M::NONE));
        let text = render(&mut p);
        assert!(text.contains("[a] src/main.rs:88:5"));
        assert!(text.contains("[b]https://example.org"));
    }
}
