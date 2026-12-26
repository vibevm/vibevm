#![deny(unsafe_code)]
mod clicks;
use super::{hint_mode::Hit, *};
pub(super) use clicks::click_mode;
use vibe_agents::term::links::safety;
const WEB_LABELS_RU: [&str; 5] = [
    "Enter Открыть в браузере",
    "В Взять в Карман",
    "Ц Цитировать в сообщение",
    "С Копировать адрес",
    "Tab — следующая ссылка · Esc",
];
const WEB_LABELS_EN: [&str; 5] = [
    "Enter Open in browser",
    "D Add to Pocket",
    "W Quote in Message",
    "C Copy address",
    "Tab next link · Esc",
];
const FILE_LABELS_RU: [&str; 8] = [
    "Enter Открыть в редакторе",
    "Alt+Enter Открыть рядом с агентом",
    "В Взять в Карман",
    "Ц Цитировать в сообщение",
    "Ф Показать в Файлах (2)",
    "Ж История строки в Журнале (4)",
    "С Копировать путь",
    "Tab — следующая ссылка · Esc",
];
const FILE_LABELS_EN: [&str; 8] = [
    "Enter Open in editor",
    "Alt+Enter Open next to agent",
    "D Add to Pocket",
    "W Quote in Message",
    "A Show in Files (2)",
    "; Line history in Log (4)",
    "C Copy path",
    "Tab next link · Esc",
];

fn preview_env() -> std::collections::BTreeMap<String, String> {
    let mut env = std::collections::BTreeMap::new();
    let host = vibe_core::settings::settings_dir()
        .filter(|p| p.is_absolute())
        .and_then(|d| vibe_agents::sessions::history::agents_at(&d.join("settings.toml")));
    let get = |section: &str, key: &str| {
        let v = host.as_ref()?.get(section)?.get(key)?.as_str()?.trim();
        (!v.is_empty()).then_some(v)
    };
    for key in ["https_proxy", "http_proxy", "no_proxy", "all_proxy"] {
        let saved = match key {
            "all_proxy" => None,
            "no_proxy" => {
                get("network", key).or_else(|| get("advanced", "http_proxy_bypass_rules"))
            }
            _ => get("network", key).or_else(|| get("advanced", "http_proxy_url")),
        };
        for k in [key.to_owned(), key.to_ascii_uppercase()] {
            if let Some(v) = saved {
                let value = if key == "no_proxy" {
                    v.replace([';', '\n'], ",")
                } else {
                    v.into()
                };
                env.insert(k, value);
            } else if let Ok(v) = std::env::var(&k) {
                env.insert(k, v);
            }
        }
    }
    env
}
impl Stage {
    pub fn unc_question(ru: bool) -> &'static str {
        if ru {
            "Открыть сетевой путь?"
        } else {
            "Open network path?"
        }
    }
    pub fn link_menu_labels(web: bool, ru: bool) -> &'static [&'static str] {
        match (web, ru) {
            (true, true) => &WEB_LABELS_RU,
            (true, false) => &WEB_LABELS_EN,
            (false, true) => &FILE_LABELS_RU,
            (false, false) => &FILE_LABELS_EN,
        }
    }
    pub fn link_popup_rows(&self) -> Vec<(usize, bool, String)> {
        if !self.link_popup {
            return vec![];
        }
        let Some(hit) = &self.link else {
            return vec![];
        };
        if self.unc {
            return vec![(1, false, Self::unc_question(self.ru).into())];
        }
        if hit.web() {
            let labels = Self::link_menu_labels(true, self.ru);
            let mut rows = vec![(1, true, labels[0].into())];
            if let Some(preview) = &self.preview
                && let Ok(data) = preview.lock()
                && let Some(text) = data.as_ref()
            {
                rows.push((2, false, text.clone()));
            }
            for (i, label) in labels[1..].iter().enumerate() {
                rows.push((i + 3, false, (*label).into()));
            }
            rows
        } else {
            Self::link_menu_labels(false, self.ru)
                .iter()
                .enumerate()
                .map(|(i, label)| (i + 1, false, (*label).into()))
                .collect()
        }
    }
    pub fn link_status_line(&self) -> Option<&'static str> {
        if self.agent || (self.link_popup && self.unc) {
            None
        } else if self.link_popup {
            Some(if self.ru {
                "Enter — открыть · В — в Карман · Ц — цитировать · С — копировать · Tab · Esc"
            } else {
                "Enter open · D Pocket · W quote · C copy · Tab next · Esc"
            })
        } else if self.link.is_some() {
            Some(if self.ru {
                "Enter — открыть · → — действия · Tab — следующая ссылка · Esc"
            } else {
                "Enter open · → actions · Tab next link · Esc"
            })
        } else {
            None
        }
    }
    pub(super) fn open_hit(&mut self, hit: Hit, confirmed: bool) {
        self.open_modified(hit, confirmed, false);
    }
    pub(super) fn open_modified(&mut self, hit: Hit, confirmed: bool, modified: bool) {
        if !self.valid(&hit.target) {
            return;
        }
        if !self.check_share(&hit, confirmed) {
            return;
        }
        let s = &self.sessions[&hit.target.0];
        if let Some(target) = links::resolve(&hit.raw, &s.cwd, &s.root, hit.slot) {
            let root = s.link_root();
            if let links::Target::Editor { path, .. } = &target
                && !unc_prompt::network(&hit.raw)
                && safety::inspect(path, root) == safety::Action::Reveal
            {
                if let Some(local) = links::reveal_path(root, path) {
                    self.requests.push_back(Request::Reveal(local));
                }
                self.status = if self.ru {
                    "Файл недоступен для открытия"
                } else {
                    "Cannot open this file"
                }
                .into();
                self.link = None;
                self.link_popup = false;
                return;
            }
            if matches!(target, links::Target::Editor { .. })
                && let Some(term) = &s.terminal
                && let Ok(t) = term.lock()
            {
                let top = t.grid().history.len().saturating_sub(s.display.scroll);
                self.log_anchor = Some((hit.target.clone(), top));
            }
            if self.route_browser(&target, &hit, modified) {
                return;
            }
            if matches!(target, links::Target::Browser(_)) && !super::super::media_card::local() {
                self.status = super::super::media_card::refusal(self.ru).into();
            } else {
                self.requests.push_back(Request::Navigate(target));
            }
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
        if hit.web() && self.settings.load_link_preview {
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
                let env = preview_env();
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
        if self.unc {
            self.unc_key(k);
            return true;
        }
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
                self.open_modified(h, false, k.modifiers.contains(M::CONTROL));
            }
            K::Char(c) if self.link_popup => {
                match c.to_lowercase().next().unwrap_or(c) {
                    'в' | 'd' => self.take_hit(h, false),
                    'ц' | 'w' => self.take_hit(h, true),
                    'с' if self.ru => self.copy_text(h.raw),
                    'c' if !self.ru => self.copy_text(h.raw),
                    'ф' | 'a' | 'ж' | ';' => {
                        if unc_prompt::network(&h.raw) {
                            self.open_hit(h, false);
                            return true;
                        }
                        if self.valid(&h.target) {
                            let s = &self.sessions[&h.target.0];
                            if let Some(links::Target::Editor { path, line, .. }) =
                                links::resolve(&h.raw, &s.cwd, &s.root, h.slot)
                            {
                                let root = s.link_root();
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

use crate::commands::tree::tui::{
    theme::{Role, Theme, Tier},
    ui::system::wrap::truncate_tail,
};
use ratatui_core::buffer::Buffer;
use unicode_width::UnicodeWidthStr;
impl Stage {
    pub fn draw_link_overlay(&self, b: &mut Buffer, area: Rect, t: &Theme) {
        let Some(h) = &self.link else { return };
        if self.draw_browser(h, b, area, t) {
            return;
        }
        let pane = self
            .sizes
            .get(&h.target.0)
            .copied()
            .unwrap_or(area)
            .intersection(area)
            .intersection(b.area);
        if pane.width < 8 || pane.height < 3 {
            return;
        }
        let iris = t.section_badge(Role::Iris);
        if pane.contains((h.x, h.y).into()) {
            b.set_style(
                Rect::new(
                    h.x,
                    h.y,
                    (h.raw.width().min((pane.right() - h.x) as usize)) as u16,
                    1,
                ),
                iris,
            );
        }
        if !self.link_popup || self.unc {
            return;
        }
        let mut rows = self.link_popup_rows();
        let w = pane.width.min((h.raw.width() + 4).clamp(42, 80) as u16);
        let hy = h.y.clamp(pane.y, pane.bottom() - 1);
        let below = pane.bottom() - hy - 1;
        let above = hy - pane.y;
        // Tab/Esc are also available on the status bar. Prefer keeping the source visible.
        if below.max(above) == rows.len() as u16 + 2 {
            rows.pop();
        }
        let height = (rows.len() as u16 + 3).min(pane.height);
        let x = h.x.max(pane.x).min(pane.right() - w);
        let y = if pane.bottom() - hy > height {
            hy + 1
        } else {
            hy.saturating_sub(height).max(pane.y)
        };
        let ascii = t.tier() == Tier::T0;
        let (top, side, bottom) = if ascii {
            (("+", "-", "+"), "|", ("+", "-", "+"))
        } else {
            (("╭", "─", "╮"), "│", ("╰", "─", "╯"))
        };
        for dy in 0..height {
            let edge = if dy == 0 {
                top
            } else if dy + 1 == height {
                bottom
            } else {
                (side, " ", side)
            };
            let line = format!("{}{}{}", edge.0, edge.1.repeat(w as usize - 2), edge.2);
            b.set_string(
                x,
                y + dy,
                line,
                ratatui_core::style::Style::reset()
                    .patch(t.modal_surface())
                    .patch(t.role_fg(Role::Iris)),
            );
        }
        if height < 3 {
            return;
        }
        let width = usize::from(w - 4);
        b.set_string(x + 2, y + 1, truncate_tail(&h.raw, width, t.tier()), iris);
        for (i, (_, accent, text)) in rows
            .into_iter()
            .take(height.saturating_sub(3) as usize)
            .enumerate()
        {
            let yy = y + 2 + i as u16;
            if accent {
                b.set_style(Rect::new(x + 1, yy, w - 2, 1), t.section_tint(Role::Iris));
            }
            let text = truncate_tail(&text, width, t.tier());
            b.set_string(x + 2, yy, &text, t.role_fg(Role::Text));
            if let Some((key, _)) = text.split_once(' ')
                && (matches!(key, "Enter" | "Alt+Enter" | "Tab") || key.width() == 1)
            {
                b.set_string(x + 2, yy, key, t.role_fg_bold(Role::Gold));
            }
        }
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
    #[test]
    fn saved_preview_proxy() {
        super::super::super::prefs_effects_tests::World::run(|w| {
            w.set("advanced.http_proxy_url", "socks5h://proxy.test:1080");
            w.set("advanced.http_proxy_bypass_rules", "localhost");
            let env = preview_env();
            assert_eq!(env["HTTP_PROXY"], "socks5h://proxy.test:1080");
            assert_eq!(env["https_proxy"], env["HTTP_PROXY"]);
            assert_eq!(env["no_proxy"], "localhost");
        });
    }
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
        assert!(text.contains("+ Message - F2"));
        assert!(text.contains("| To: "));
    }
    #[test]
    fn hints_place_badge_on_first_cell_and_preserve_surrounding_spaces() {
        let mut p = fixture();
        p.stage.hint_key(KeyEvent::new(K::Char(';'), M::NONE));
        let text = render(&mut p);
        assert!(text.contains(" arc/main.rs:88:5"), "{text}");
        assert!(text.contains(" bttps://example.org"), "{text}");
    }
    #[test]
    fn unc_question_link_labels_footer_and_preview_gate() {
        use super::super::super::agents_bridge::display_text;
        let mut p = fixture();
        let hits = p.stage.hits(false);
        let file_hit = hits[0].clone();
        let web_hit = hits[1].clone();
        p.stage.ru = true;
        for (ru, lang, text) in [
            (true, UiLang::Ru, "Открыть сетевой путь?"),
            (false, UiLang::En, "Open network path?"),
        ] {
            assert_eq!(Stage::unc_question(ru), text);
            assert_eq!(display_text(text, true, lang), text);
        }
        let mut unc_hit = file_hit.clone();
        for host in ["WSL$", "Wsl.Localhost"] {
            unc_hit.raw = format!(r"\\{host}\share\main.rs");
            p.stage.open_hit(unc_hit.clone(), false);
            assert!(!p.stage.unc);
        }
        unc_hit.raw = r"\\server\share\main.rs".into();
        p.stage.open_hit(unc_hit, false);
        assert!(p.stage.unc && p.stage.link_popup);
        let link = p.stage.link.clone().unwrap();
        p.stage.ru = true;
        for c in "КкСсCc".chars() {
            p.stage.clipboard = None;
            assert!(p.stage.link_key(KeyEvent::new(K::Char(c), M::NONE)));
            assert_eq!(
                p.stage.clipboard.as_deref(),
                "Сс".contains(c).then_some(link.raw.as_str())
            );
        }
        assert!(p.stage.link_key(KeyEvent::new(K::Esc, M::NONE)));
        let after = p.stage.link.as_ref().unwrap();
        assert_eq!((&after.raw, after.x, after.y), (&link.raw, link.x, link.y));
        assert!(!p.stage.unc && !p.stage.link_popup);
        p.stage.ru = true;
        p.stage.link = Some(file_hit);
        p.stage.menu_link();
        let file_rows: Vec<String> = p
            .stage
            .link_popup_rows()
            .into_iter()
            .map(|(_, _, s)| s)
            .collect();
        assert!(file_rows.contains(&"Ф Показать в Файлах (2)".to_string()));
        assert!(file_rows.contains(&"Ж История строки в Журнале (4)".to_string()));
        assert!(!p.stage.status_line().is_empty());
        p.stage.ru = false;
        let en_file_rows: Vec<String> = p
            .stage
            .link_popup_rows()
            .into_iter()
            .map(|(_, _, s)| s)
            .collect();
        assert!(en_file_rows.contains(&"A Show in Files (2)".to_string()));
        assert!(en_file_rows.contains(&"; Line history in Log (4)".to_string()));
        p.stage.settings.load_link_preview = false;
        p.stage.link = Some(web_hit);
        p.stage.menu_link();
        assert!(p.stage.preview.is_none());
        p.stage.ru = true;
        let ru_web_rows: Vec<String> = p
            .stage
            .link_popup_rows()
            .into_iter()
            .map(|(_, _, s)| s)
            .collect();
        assert!(ru_web_rows.contains(&"С Копировать адрес".to_string()));
        p.stage.ru = false;
        let en_web_rows: Vec<String> = p
            .stage
            .link_popup_rows()
            .into_iter()
            .map(|(_, _, s)| s)
            .collect();
        assert!(en_web_rows.contains(&"C Copy address".to_string()));
    }
    #[test]
    fn physical_copy_key() {
        for c in "cCсСкКrR".chars() {
            let mut p = fixture();
            let st = &mut p.stage;
            let h = st.hits(false)[1].clone();
            st.link = Some(h.clone());
            st.settings.load_link_preview = false;
            st.menu_link();
            assert!(st.link_key(KeyEvent::new(K::Char(c), M::NONE)));
            assert_eq!(
                st.clipboard.as_deref(),
                (if st.ru { "сС" } else { "cC" })
                    .contains(c)
                    .then_some(h.raw.as_str())
            );
        }
    }
    mod network;
    mod refusal;
    #[test]
    fn fold21_frames() {
        super::super::vis1b_m4_m9_frames::fold21(fixture);
    }
}
