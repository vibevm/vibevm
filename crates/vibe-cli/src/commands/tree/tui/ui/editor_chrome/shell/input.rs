#![deny(unsafe_code)]
use super::*;
use FileEditAction as A;
impl EditorShell {
    pub fn request(&mut self, req: MarkdownRequest) {
        let text = match &req {
            MarkdownRequest::Open(t)
            | MarkdownRequest::Language(t)
            | MarkdownRequest::EditLink(_, t) => t.clone(),
        };
        self.active_modal = Some(ShellModal::Prompt(req, text));
    }
    fn modal(&mut self, event: &Event) -> A {
        let code = match event {
            Event::Key(k) if k.kind != KeyEventKind::Release => k.code,
            Event::Mouse(m) if m.kind == MouseEventKind::Down(MouseButton::Left) => match self
                .buttons
                .iter()
                .position(|r| r.contains((m.column, m.row).into()))
            {
                Some(0) => K::Enter,
                Some(_) => K::Esc,
                None => return A::Keep,
            },
            Event::Paste(s) => {
                if let Some(ShellModal::Prompt(_, text)) = &mut self.active_modal {
                    text.push_str(s.trim())
                }
                return A::Keep;
            }
            _ => return A::Keep,
        };
        if code == K::Esc {
            self.active_modal = None;
            return A::Keep;
        }
        match self.active_modal.as_mut().unwrap() {
            ShellModal::Margins(m) => {
                let r = m.key(code, self.prefs.size_lock);
                if r != RulerAction::None {
                    self.active_modal = None;
                }
                return self.ruler_result(r);
            }
            ShellModal::Prompt(_, text) => match code {
                K::Char(c) => text.push(c),
                K::Backspace => {
                    text.pop();
                }
                _ => {}
            },
            _ => {}
        }
        if code == K::Enter
            && let Some(ShellModal::Prompt(r, t)) = self.active_modal.take()
        {
            return A::Prompt(r, t);
        }
        A::Keep
    }
    fn ruler_result(&mut self, r: RulerAction) -> A {
        if r != RulerAction::None {
            self.focus = Editor;
            self.ruler.cancel();
        }
        match r {
            RulerAction::CommitDocLayout(d) => A::Layout(Some(d)),
            RulerAction::None | RulerAction::Cancelled => A::Keep,
            _ => A::Ruler(r),
        }
    }
    fn focus(&mut self, next: ShellFocus) {
        self.ruler.cancel();
        self.ribbon.focus = RibbonFocus::Inactive;
        self.focus = next;
        match next {
            Editor | Panel(_) => {}
            Ribbon => self.ribbon.focus = RibbonFocus::TabStrip,
            Ruler => {
                self.ruler
                    .key(KeyEvent::new(K::F(6), M::NONE), &TreeSettings::new());
            }
        }
    }
    pub fn handle(&mut self, event: &Event, map: &vibe_actions::Keymap) -> A {
        if self.active_modal.is_some() {
            return self.modal(event);
        }
        if let Event::Key(k) = event
            && k.kind == KeyEventKind::Press
            && !matches!(self.ribbon.focus, RibbonFocus::FileMenu { .. })
        {
            if k.code == K::F(6) {
                let reverse = k.modifiers.contains(M::SHIFT);
                self.focus(self.docks.next_focus(self.focus, reverse));
                return A::Keep;
            }
            if k.modifiers == M::CONTROL
                && matches!(
                    crate::commands::tree::tui::keymap_bridge::event_to_key(event).map(|k| k.code),
                    Some(vibe_actions::KeyCode::Char('l' | 'L'))
                )
            {
                return A::Command("toggle.lock");
            }
        }
        let result = self.ribbon.handle(event, Instant::now());
        if result != RibbonEvent::Ignored {
            if self.focus == Ruler {
                self.ruler.cancel();
            }
            self.focus = if self.ribbon.focused() {
                Ribbon
            } else {
                Editor
            };
            return match result {
                RibbonEvent::OpenSearchActions => A::OpenSearchActions,
                RibbonEvent::Invoke(a) => A::Invoke(a),
                RibbonEvent::SetWidthPreset(_) | RibbonEvent::SetMarginPreset(_)
                    if self.prefs.size_lock =>
                {
                    A::Ruler(RulerAction::LockedNotice)
                }
                RibbonEvent::SetWidthPreset(Some(w)) => self.width(w),
                RibbonEvent::SetWidthPreset(None) => A::Command("layout.fit"),
                RibbonEvent::SetMarginPreset(p) => {
                    use super::super::ribbon::MarginPreset::*;
                    let mut d = self.ruler.preview();
                    d.margins = match p {
                        Normal => [4, 4, 1, 1],
                        Narrow => [2, 2, 1, 1],
                        Wide => [8, 8, 1, 1],
                        Compact => [0; 4],
                    };
                    A::Margins(d)
                }
                RibbonEvent::Mode(m) => A::Pref("vibe.editor.shell.ribbon", m.label().into()),
                _ => A::Keep,
            };
        }
        if self.focus == Ribbon {
            return A::Keep;
        }
        match event {
            Event::Key(k) if self.focus == Ruler => {
                let r = self.ruler.key(*k, &TreeSettings::new());
                self.ruler_result(r)
            }
            Event::Key(k) => Self::handle_key(*k, map),
            Event::Mouse(m) => self.handle_mouse(*m),
            _ if self.focus == Ruler => A::Keep,
            _ => A::Pass,
        }
    }
    fn handle_key(k: KeyEvent, map: &vibe_actions::Keymap) -> A {
        if !k.modifiers.intersects(M::SUPER | M::META | M::HYPER)
            && let Some(mut key) =
                crate::commands::tree::tui::keymap_bridge::event_to_key(&Event::Key(k))
        {
            if let vibe_actions::KeyCode::Char(c) = &mut key.code {
                if k.modifiers.contains(M::SHIFT) {
                    c.make_ascii_uppercase();
                } else if !k.modifiers.is_empty() {
                    c.make_ascii_lowercase();
                }
            }
            if let vibe_actions::Match::Found(addr, _) =
                map.resolve(&[key], |a| a.group() == "vibe.editor.shell")
                && addr.name() == "toggle.wrap"
            {
                return A::Command("toggle.wrap");
            }
        }
        match (k.modifiers, k.code) {
            (M::NONE, K::F(5)) => A::Command("goto.open"),
            (M::ALT, K::PageDown) => A::Command("goto.next"),
            (M::ALT, K::PageUp) => A::Command("goto.prev"),
            (M::ALT, K::Char('-')) => A::Command("markup.less"),
            (M::ALT, K::Char('=')) => A::Command("markup.more"),
            (M::ALT, K::Char('[' | ',')) | (M::CONTROL, K::Char('-')) => A::Command("width.narrow"),
            (M::ALT, K::Char(']' | '.')) | (M::CONTROL, K::Char('+' | '=')) => {
                A::Command("width.widen")
            }
            (M::ALT, K::Char('u' | 'U')) => A::Command("toggle.fit"),
            (M::ALT, K::Char('8')) | (M::SHIFT, K::F(8)) => A::Command("toggle.marks"),
            _ => A::Pass,
        }
    }
    fn handle_mouse(&mut self, m: ratatui_crossterm::crossterm::event::MouseEvent) -> A {
        let down = m.kind == MouseEventKind::Down(MouseButton::Left);
        let (x, y) = (m.column, m.row);
        if down
            && self
                .last_ruler_hits
                .iter()
                .any(|&(a, b, _)| (a, b) == (x, y))
        {
            self.focus = Ruler;
        } else if down && self.focus == Ruler {
            self.focus(Editor)
        }
        if self.focus == Ruler {
            let r = self.ruler.mouse(m, &self.last_ruler_hits);
            return self.ruler_result(r);
        }
        if !down {
            return A::Pass;
        }
        if let Some((_, n)) = self
            .last_keybar_hits
            .iter()
            .find(|(r, _)| r.contains((x, y).into()))
        {
            return if *n == 5 {
                A::Command("goto.open")
            } else if *n == 9 {
                self.focus(Ribbon);
                A::Keep
            } else {
                A::Key(*n)
            };
        }
        match self.last_status_hits.hit_test(x, y) {
            Some(Target::FlagsMenu) => {
                self.set_notice(self.flag_labels.join(" · "));
                A::Keep
            }
            Some(Target::GotoLine) => A::Command("goto"),
            Some(Target::Stats) => A::Command("file.stats"),
            Some(Target::CycleMode) => A::Key(3),
            Some(Target::SelectMode(i)) => A::Command(
                ["mode.reading", "mode.live", "mode.source", "split"]
                    .get(i)
                    .copied()
                    .unwrap_or("syntax.language"),
            ),
            Some(Target::WidthMinus) => A::Command("width.narrow"),
            Some(Target::WidthPlus) => A::Command("width.widen"),
            Some(Target::WidthSlider) => {
                if self.prefs.size_lock {
                    return A::Ruler(RulerAction::LockedNotice);
                }
                let (r, _) = self
                    .last_status_hits
                    .hits
                    .iter()
                    .find(|(r, _)| r.contains((x, y).into()))
                    .unwrap();
                self.width(40 + 120 * (x - r.x) / r.width.saturating_sub(1).max(1))
            }
            Some(Target::CustomAction(a)) => A::Command(a),
            None => A::Pass,
        }
    }
    fn width(&self, w: u16) -> A {
        let mut d = self.ruler.preview();
        let w = w.clamp(40, 160);
        d.resize(i32::from(w) - i32::from(d.text_width), None);
        d.text_width = w;
        A::Layout(Some(d))
    }
    pub fn command(&mut self, id: &str) -> Option<A> {
        let p = self.prefs;
        let s = p.shell;
        if p.size_lock
            && matches!(
                id,
                "width.narrow"
                    | "width.widen"
                    | "width.focus"
                    | "toggle.fit"
                    | "layout.symmetric"
                    | "layout.reset.doc"
                    | "margins.menu"
                    | "margins.dialog"
            )
        {
            return Some(A::Ruler(RulerAction::LockedNotice));
        }
        Some(match id {
            "open.appearance" => A::OpenAppearanceSettings,
            "toggle.lock" => A::Pref(PAGE_SIZE_LOCK, (!p.size_lock).into()),
            "toggle.compact" => A::Pref(PAGE_COMPACT, (!p.compact).into()),
            "spacing.menu" => A::Pref(
                PAGE_PARAGRAPH_SPACING,
                i64::from((p.paragraph_spacing + 1) % 3).into(),
            ),
            "margins.menu" | "margins.dialog" => {
                self.active_modal = Some(ShellModal::Margins(
                    MarginsModal::open(self.ruler.preview(), false).unwrap(),
                ));
                A::Keep
            }
            "width.narrow" => self.width(self.spec.text_width.saturating_sub(4)),
            "width.widen" => self.width(self.spec.text_width.saturating_add(4)),
            "width.focus" => {
                self.focus(Ruler);
                A::Keep
            }
            "layout.symmetric" => {
                let mut d = self.ruler.preview();
                let w = d.width();
                d.sheet_left_offset = -(w / 2) as i16;
                d.sheet_right_offset = (w - w / 2) as i16;
                A::Layout(Some(d))
            }
            "layout.reset.doc" => A::Layout(None),
            "ribbon.mode" => {
                self.focus(Ribbon);
                self.ribbon.focus = RibbonFocus::Dropdown {
                    item_idx: super::super::ribbon::COLLAPSE,
                    sub_idx: 0,
                };
                A::Keep
            }
            // An explicit ribbon command is not a user shortcut.
            "ribbon.pin" => self.handle(
                &Event::Key(KeyEvent::new(K::F(9), M::SHIFT)),
                &vibe_actions::Keymap::new(),
            ),
            "keytips.mode" => {
                use KeyTipsMode::*;
                A::Pref(
                    "vibe.editor.shell.keytips",
                    match s.keytips {
                        OnEntry => Tabs,
                        Tabs => Always,
                        Always => OnEntry,
                    }
                    .label()
                    .into(),
                )
            }
            "ruler.menu" => {
                use RulerMode::*;
                A::Pref(
                    "vibe.editor.shell.ruler",
                    match s.ruler {
                        Off => Thin,
                        Thin => Full,
                        Full => Off,
                    }
                    .label()
                    .into(),
                )
            }
            _ => return None,
        })
    }
}

#[test]
fn wrap_dispatch_follows_live_overlay() {
    use vibe_actions::{KeymapOverlay, RawBindingEntry};
    let bundle = WorkspaceActionBundle::build();
    let raw = std::collections::BTreeMap::from([(
        ActionAddr::new("vibe.editor.shell", "toggle.wrap")
            .unwrap()
            .to_string(),
        RawBindingEntry {
            line: 1,
            keys: vec!["Ctrl+Alt+W".into()],
        },
    )]);
    let (overlay, issues) = KeymapOverlay::from_raw_bindings(&raw, &bundle.registry);
    assert!(issues.is_empty(), "{issues:?}");
    let live = overlay.apply(&bundle.keymap, &bundle.registry);
    let wraps = |k, map| matches!(EditorShell::handle_key(k, map), A::Command("toggle.wrap"));
    for key in [
        KeyEvent::new(K::Char('z'), M::ALT),
        KeyEvent::new(K::Char('Z'), M::ALT),
        KeyEvent::new(K::F(5), M::SHIFT),
    ] {
        assert!(wraps(key, &bundle.keymap));
        assert!(!wraps(key, &live));
    }
    let rebound = KeyEvent::new(K::Char('w'), M::CONTROL | M::ALT);
    assert!(!wraps(rebound, &bundle.keymap));
    assert!(wraps(rebound, &live));
}
