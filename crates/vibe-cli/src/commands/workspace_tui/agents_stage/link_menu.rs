#![deny(unsafe_code)]
use super::{hint_mode::Hit, *};
use vibe_agents::term::links::{safety, unc};
impl Hit {
    pub fn web(&self) -> bool {
        self.raw.starts_with("https://") || self.raw.starts_with("http://")
    }
}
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
    "C Copy URL",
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
        if self.agent {
            return None;
        }
        if self.link_popup && self.unc {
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
        if !self.valid(&hit.target) {
            return;
        }
        if !confirmed && unc::host(&hit.raw).is_some() {
            self.preview = None;
            self.link = Some(hit);
            self.link_popup = true;
            self.unc = true;
            self.normal_focus = Some(DangerModalState::normal());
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
        if self.unc {
            if let K::Char(c) = k.code
                && "сСcC".contains(c)
                && let Some(h) = &self.link
            {
                self.copy_text(h.raw.clone());
                return true;
            }
            match self
                .normal_focus
                .get_or_insert_with(DangerModalState::normal)
                .handle_key(k)
            {
                DangerOutcome::Confirmed => {
                    if let Some(h) = self.link.clone() {
                        self.open_hit(h, true);
                    }
                }
                DangerOutcome::Cancelled => {
                    self.unc = false;
                    self.link_popup = false;
                }
                DangerOutcome::Pending => (),
            }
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
                self.open_hit(h, false);
            }
            K::Char(c) if self.link_popup => {
                match c.to_lowercase().next().unwrap_or(c) {
                    'в' | 'd' => self.take_hit(h, false),
                    'ц' | 'w' => self.take_hit(h, true),
                    'с' | 'c' => self.copy_text(h.raw),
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
    #[test]
    fn unc_question_link_labels_footer_and_preview_gate() {
        use super::super::super::agents_bridge::display_text;
        let mut p = fixture();
        let hits = p.stage.hits(false);
        let file_hit = hits[0].clone();
        let web_hit = hits[1].clone();

        p.stage.ru = true;
        assert_eq!(Stage::unc_question(true), "Открыть сетевой путь?");
        assert_eq!(
            display_text(Stage::unc_question(true), true, UiLang::Ru),
            "Открыть сетевой путь?"
        );
        assert_eq!(Stage::unc_question(false), "Open network path?");
        assert_eq!(
            display_text(Stage::unc_question(false), true, UiLang::En),
            "Open network path?"
        );

        let mut unc_hit = file_hit.clone();
        unc_hit.raw = r"\\server\share\main.rs".into();
        p.stage.open_hit(unc_hit, false);
        assert!(p.stage.unc && p.stage.link_popup);
        let link = p.stage.link.clone().unwrap();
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
        assert!(en_web_rows.contains(&"C Copy URL".to_string()));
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
                "cCсС".contains(c).then_some(h.raw.as_str())
            );
        }
    }
    #[test]
    fn fold21_frames() {
        let Some(dir) = std::env::var_os("FOLD21_C1_FRAMES_DIR").map(std::path::PathBuf::from)
        else {
            return;
        };
        std::fs::create_dir_all(&dir).unwrap();
        let save = |p: &mut Pult, name: &str| {
            let r = Rect::new(0, 0, 120, 36);
            let mut buf = Buffer::empty(r);
            p.render(
                &mut buf,
                r,
                &Theme::new(PaletteName::RosePine, Tier::T3),
                UiLang::Ru,
                &[],
            );
            use ratatui_core::style::{Color, Modifier};
            use std::fmt::Write;
            let mut ansi = String::new();
            for row in buf.content.chunks(120) {
                let mut last = None;
                for cell in row {
                    if last != Some(cell.style()) {
                        last = Some(cell.style());
                        ansi.push_str("\x1b[0m");
                        for (code, color) in [(38, cell.fg), (48, cell.bg)] {
                            match color {
                                Color::Rgb(r, g, b) => {
                                    write!(ansi, "\x1b[{code};2;{r};{g};{b}m").unwrap()
                                }
                                Color::Indexed(i) => write!(ansi, "\x1b[{code};5;{i}m").unwrap(),
                                _ => (),
                            }
                        }
                        for (flag, code) in [
                            (Modifier::BOLD, 1),
                            (Modifier::UNDERLINED, 4),
                            (Modifier::REVERSED, 7),
                        ] {
                            if cell.modifier.contains(flag) {
                                write!(ansi, "\x1b[{code}m").unwrap();
                            }
                        }
                    }
                    ansi.push_str(cell.symbol());
                }
                ansi.push_str("\x1b[0m\n");
            }
            std::fs::write(dir.join(name), ansi).unwrap();
        };
        let mut p = fixture();
        p.stage.ru = true;
        p.stage.link = Some(p.stage.hits(false)[1].clone());
        p.stage.settings.load_link_preview = false;
        p.stage.menu_link();
        save(&mut p, "01-link-menu-ru-T3.ansi");
        let mut p = fixture();
        p.stage.ru = true;
        p.stage
            .settings
            .grants
            .extend(["claude".into(), "codex".into()]);
        let mut page = settings::Page {
            tab: 5,
            row: 5,
            ..Default::default()
        };
        page.key(K::Enter, &mut p.stage.settings);
        p.stage.page = Some(page);
        save(&mut p, "02-grants-reset-prompt-ru-T3.ansi");
    }
}
