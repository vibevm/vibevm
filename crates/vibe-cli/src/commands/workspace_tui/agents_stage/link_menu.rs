#![deny(unsafe_code)]
use super::{hint_mode::Hit, *};
use vibe_agents::term::links::{safety, unc};
impl Stage {
    pub(super) fn open_hit(&mut self, hit: Hit, confirmed: bool) {
        if !self.valid(&hit.target) {
            return;
        }
        if !confirmed && unc::host(&hit.raw).is_some() {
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
        self.link_popup = true;
        self.preview = None;
        let Some(hit) = &self.link else { return };
        if hit.raw.starts_with("https://") || hit.raw.starts_with("http://") {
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
