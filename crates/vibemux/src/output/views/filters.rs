#![deny(unsafe_code)]
use super::*;
use crate::input::KeyModifiers;

pub(super) fn matches(row: &sessions::Running<'_>, query: &str, lang: UiLang) -> bool {
    let q = query.to_lowercase();
    let state = if row.clients.is_empty() {
        lang.tr("detached", "отключена")
    } else {
        lang.tr("attached", "подключена")
    };
    [row.name, state, &row.status(lang).2, row.activity]
        .into_iter()
        .chain(row.clients.iter().copied())
        .any(|s| s.to_lowercase().contains(&q))
}

impl Views {
    fn local_query(&self) -> Option<&str> {
        match self.page {
            "sessions" | "switcher" if self.filtering || !self.query.is_empty() => {
                Some(&self.query)
            }
            "windows" if self.windows.editing => Some(&self.windows.query),
            "grids" => self.gallery.as_ref()?.query.as_deref(),
            "settings" => self.settings.as_ref()?.filter.as_deref(),
            _ => None,
        }
    }
    pub(super) fn clear_filter(&mut self) {
        match self.page {
            "windows" if self.windows.editing => self.windows = Default::default(),
            "grids" => {
                if let Some(g) = &mut self.gallery {
                    g.query = None
                }
            }
            "sessions" if self.filtering => self.picker.selected = 0,
            _ => (),
        }
        self.filtering = false;
        self.query.clear();
        self.cycle = 0;
    }
    pub(super) fn filter_input(&mut self, key: Option<KeyEvent>, lang: UiLang) -> Option<KeyEvent> {
        let event = key?;
        if let Some(q) = self.local_query() {
            if event.modifiers.contains(KeyModifiers::CONTROL)
                && matches!(event.code, K::Char('k' | 'K'))
            {
                let query = q.to_owned();
                self.close();
                self.page = "search";
                self.query = query;
                self.search.set(search::Scope::All, &self.query, &[], lang);
                return None;
            }
            if event.code == K::Esc && self.page != "settings" {
                self.clear_filter();
                return None;
            }
        }
        if matches!(self.page, "sessions" | "switcher")
            && event.code == K::Char('/')
            && self.local_query().is_none()
        {
            self.filtering = true;
            self.picker.selected = 0;
            self.cycle = 0;
            return None;
        }
        if self.page == "sessions" && self.filtering {
            match event.code {
                K::Char(c) if !c.is_control() => self.query.push(c),
                K::Backspace => {
                    self.query.pop();
                }
                _ => return key,
            }
            self.picker.selected = 0;
            return None;
        }
        key
    }
    pub(super) fn filter_footer(&self, d: Display, b: &mut Buffer) {
        let Some(q) = self.local_query() else { return };
        if b.area.is_empty() {
            return;
        }
        let title = d.lang.tr("Search everywhere", "Искать везде");
        let line = format!(" Ctrl+K {title} · Esc · ⌕ {q}▏");
        let width = b.area.width as usize;
        b.set_stringn(
            b.area.x,
            b.area.bottom() - 1,
            format!("{line:width$}"),
            width,
            vibe_tui_kit::UiTokens::for_tier(d.tier).ribbon,
        );
    }
}

#[test]
fn local_filter_frames() {
    let (mut model, surfaces) = overlays::tests::sample();
    model.sessions.get_mut(&SessionId(2)).unwrap().name = "three-infra".into();
    let model = model.snapshot();
    let projection = wm::project(
        &model.windows[&WindowId(1)].intention,
        Size {
            cols: 120,
            rows: 36,
        },
        wm::ExclusiveZones::default(),
        1,
        wm::DEFAULT_MIN_TILE,
    );
    for lang in [UiLang::En, UiLang::Ru] {
        let d = Display {
            width: 120,
            height: 36,
            tier: vibe_tui_kit::UiTier::T3,
            lang,
        };
        for page in ["sessions", "grids", "settings", "windows", "switcher"] {
            let mut v = Views::default();
            v.load_path(d, None);
            v.page = page;
            if page == "grids" {
                let mut g = grids::Gallery::load_in(v.preferences.as_ref().unwrap(), lang);
                g.grids[1].spec.name = "Three slots".into();
                v.gallery = Some(g);
            }
            let paint = |v: &mut Views, k: KeyEvent| {
                let mut b = Buffer::empty(Rect::new(0, 0, 120, 36));
                v.paint(
                    d,
                    &model,
                    ClientId(1),
                    &surfaces,
                    &mut b,
                    Some(k),
                    &mut Pending::default(),
                    &projection,
                );
                b.content.iter().map(|c| c.symbol()).collect::<String>()
            };
            let mut frame = String::new();
            for c in "/three".chars() {
                frame = paint(&mut v, K::Char(c).into());
            }
            assert!(
                frame.contains(lang.tr("Search everywhere", "Искать везде")),
                "{page}"
            );
            if page == "grids" {
                assert!(
                    frame.contains("Three slots")
                        && !frame.contains("built-in · tiled")
                        && !frame.contains("встроенная · tiled")
                );
            }
            if page == "sessions" {
                assert!(frame.contains("three-infra") && !frame.contains("app "));
                let restored = paint(&mut v, K::Esc.into());
                assert!(restored.contains("three-infra") && restored.contains("app "));
                for c in "/three".chars() {
                    paint(&mut v, K::Char(c).into());
                }
            }
            let frame = paint(&mut v, KeyEvent::new(K::Char('k'), KeyModifiers::CONTROL));
            assert_eq!(v.page, "search");
            assert_eq!(v.query, "three");
            assert!(frame.contains("three-infra"), "{page}");
        }
    }
}
