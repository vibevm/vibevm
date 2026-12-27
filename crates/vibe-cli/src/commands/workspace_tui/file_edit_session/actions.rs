#![deny(unsafe_code)]
use super::*;
impl WorkspaceApp {
    pub(super) fn apply_edit_action(&mut self, mut action: A, e: Option<&Event>, busy: bool) {
        let Some(s) = self.file_edit.as_mut() else {
            return;
        };
        if s.external_pending() {
            return;
        }
        let name = match &action {
            A::Invoke(addr) => addr.name(),
            A::Command(id) => *id,
            _ => "",
        };
        let name = name
            .strip_prefix("action://vibe.editor.shell/")
            .unwrap_or(name);
        if s.prompt.is_none() && !s.original() && s.transfer(name, self.lang) {
            self.collect_preview_transfer();
            return;
        }
        if name == "blame.toggle" {
            s.blame.enabled = !s.blame.enabled;
            self.sync_blame();
            return;
        }
        if name.starts_with("review.show.") || name.starts_with("review.base.") {
            s.review_command(name, self.lang);
            return;
        }
        if s.original() && name != "tab.review" {
            s.original_action(
                action,
                e,
                &self.theme,
                self.user_keymap.effective_keymap(),
                self.lang,
            );
            return;
        }
        if name.starts_with("review.") || name == "tab.review" {
            s.review_action(name, busy, self.lang);
            return;
        }
        let closing = s.prompt.is_some();
        let before_rev = s.editor.revision();
        if matches!(action, A::OpenSearchActions | A::Key(1)) {
            self.open_workspace_search(matches!(action, A::OpenSearchActions));
            return;
        }
        if let A::Invoke(addr) = &action {
            if let Some(a) = s.shell.command(addr.name()) {
                action = a;
            }
        }
        if let A::Command(id) = action
            && let Some(a) = s.shell.command(id)
        {
            action = a;
        }
        let outcome = if matches!(action, A::Pass) {
            let Some(e) = e else {
                return;
            };
            let paste;
            let e = if !closing
                && !s.editor.inner()
                && matches!(e,Event::Mouse(m) if matches!(m.kind,ratatui_crossterm::crossterm::event::MouseEventKind::Down(ratatui_crossterm::crossterm::event::MouseButton::Middle)) && matches!(&s.editor,Source(ed) if ed.last_body_rect.contains((m.column,m.row).into())))
            {
                paste = s.review_view.options.paste(|| {
                    #[cfg(target_os = "linux")]
                    if clipboard::ClipboardMode::current() == clipboard::ClipboardMode::Local {
                        use arboard::{GetExtLinux, LinuxClipboardKind};
                        if let Some(text) = arboard::Clipboard::new()
                            .ok()
                            .and_then(|mut c| {
                                c.get().clipboard(LinuxClipboardKind::Primary).text().ok()
                            })
                            .filter(|s| !s.is_empty())
                        {
                            return Some(text);
                        }
                    }
                    s.editor
                        .selected()
                        .or_else(|| s.review_view.options.selection.clone())
                });
                let Some(event) = paste.as_ref() else { return };
                event
            } else {
                e
            };
            let remapped;
            let e = if !closing
                && s.editor.inner()
                && let Event::Key(k) = e
                && k.modifiers == ratatui_crossterm::crossterm::event::KeyModifiers::ALT
                && matches!(k.code, K::PageUp | K::PageDown)
            {
                use ratatui_crossterm::crossterm::event::{KeyEvent, KeyModifiers as M};
                remapped = Event::Key(KeyEvent::new(
                    K::F(3),
                    if k.code == K::PageUp {
                        M::SHIFT
                    } else {
                        M::NONE
                    },
                ));
                &remapped
            } else {
                e
            };
            let Some(event) = self.markdown_event(e) else {
                return;
            };
            let Some(s) = self.file_edit.as_mut() else {
                return;
            };
            if let Some(toggle) = s.zen_key(&event) {
                if toggle {
                    self.toggle_editor_zen(std::time::Instant::now());
                }
                return;
            }
            s.input(&event, &self.theme, self.user_keymap.effective_keymap())
        } else {
            self.run_shell_action(action)
        };
        let Some(s) = self.file_edit.as_mut() else {
            return;
        };
        if let Markdown(e) = &mut s.editor
            && let Some(r) = e.take_markdown_request()
        {
            s.shell.request(r);
        }
        if s.review_view.options.flag("middleClickPaste") == Some(true)
            && let Some(text) = s
                .editor
                .selected()
                .filter(|v| v.len() <= clipboard::MAX_COPY_BYTES)
        {
            s.review_view.options.selection = Some(text);
        }
        let (p, spec) = s.editor.geometry(&self.theme);
        s.shell.refresh(p, spec);
        s.poll_map();
        if let Some(position) = s.editor.take_nav_checkpoint().or(s.jump_from.take()) {
            s.push_nav(&mut self.editor_nav, position);
        }
        if s.editor.revision() != before_rev {
            self.edit_locations.record(s.location());
        }
        if s.zen.is_none()
            && let Source(ed) = &s.editor
            && ed.minimap_visible() != self.editor_prefs.minimap_visible
        {
            self.editor_prefs.minimap_visible = ed.minimap_visible();
            #[cfg(not(test))]
            if let Ok(loaded) = crate::commands::prefs::load(&self.root) {
                let _ = set_editor_pref_key(
                    &loaded.paths,
                    EDITOR_MINIMAP_VISIBLE,
                    ed.minimap_visible().into(),
                );
            }
        }

        if let Some(seq) = s.editor.take_osc52_sequence() {
            let mut out = std::io::stdout().lock();
            let _ = out.write_all(seq.as_bytes()).and_then(|_| out.flush());
        }
        match outcome {
            Outcome::ToggleZen => {
                self.toggle_editor_zen(std::time::Instant::now());
                return;
            }
            Outcome::Save => {
                if let Err(err) = s.save(busy, self.history_sink.as_ref(), self.lang) {
                    s.shell.set_notice(err.to_string());
                    return;
                }
                s.shell.set_notice(self.lang.tr("Saved", "Сохранено"));
                self.files.refresh();
                self.embedded_files.refresh();
                if !closing {
                    return;
                }
            }
            Outcome::PromptDiscard => {
                s.prompt = Some(2);
                return;
            }
            Outcome::Keep => return,
            Outcome::NavigateBack => {
                if !self.navigate_editor_back() && !self.return_stack.is_empty() {
                    self.return_to_previous_frame();
                }
                return;
            }
            Outcome::NavigateForward => {
                self.navigate_editor_forward();
                return;
            }
            Outcome::NavigateLastEdit => {
                self.navigate_last_edit();
                return;
            }
            Outcome::Cancel => {}
        }
        let embedded = matches!(s.origin, Origin::Embedded);
        s.push_nav(&mut self.editor_nav, s.location().position);
        s.detach(&mut self.editor_nav);
        self.file_edit = None;
        if self.active == Screen::Log && self.return_to_previous_frame() {
            self.log.reload_diff();
            return;
        }
        self.active = if embedded {
            Screen::Worktrees
        } else {
            Screen::Files
        };
        self.set_embedded_focus(embedded);
    }
}
