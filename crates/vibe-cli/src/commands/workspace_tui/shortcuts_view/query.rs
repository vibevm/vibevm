#![deny(unsafe_code)]
use super::*;
impl ShortcutsView {
    pub(in crate::commands::workspace_tui) fn new(app: &WorkspaceApp, host: ShortcutsHost) -> Self {
        let mut view = Self::with_map(
            &app.actions,
            app.user_keymap.effective_keymap(),
            &WorkspaceActionCtx::live(app),
            app.active,
            app.lang,
            host,
        );
        for e in &mut view.entries {
            e.modified = app.user_keymap.is_modified(&e.addr, &app.actions.keymap);
        }
        view.issue_banner = app.user_keymap.issue_banner(app.lang);
        view.issue_path = app.user_keymap.issue_detail_path(app.lang);
        view.revision = app.user_keymap.revision;
        view
    }
    #[cfg(test)]
    pub(in crate::commands::workspace_tui) fn build(
        bundle: &WorkspaceActionBundle,
        ctx: &Ctx,
        screen: Screen,
        lang: UiLang,
        host: ShortcutsHost,
    ) -> Self {
        Self::with_map(bundle, &bundle.keymap, ctx, screen, lang, host)
    }
    fn with_map(
        bundle: &WorkspaceActionBundle,
        map: &vibe_actions::Keymap,
        ctx: &Ctx,
        screen: Screen,
        lang: UiLang,
        host: ShortcutsHost,
    ) -> Self {
        let editor = ctx.get::<WorkspaceActionCtx>().and_then(|c| {
            if c.in_source_editor {
                Some(ActiveEditorKind::Source)
            } else if c.in_markdown_editor {
                Some(ActiveEditorKind::Markdown)
            } else {
                None
            }
        });
        let diff = ctx
            .get::<WorkspaceActionCtx>()
            .is_some_and(|c| c.diff_active);
        let active = if ctx
            .get::<WorkspaceActionCtx>()
            .is_some_and(|c| c.compare_active)
        {
            "files.compare"
        } else if diff {
            "diff"
        } else {
            scope_for_screen(screen, editor)
        };
        let mut view = Self {
            screen: Some(screen),
            host,
            ..Default::default()
        };
        let scopes = super::super::actions_catalog::scope_chain_for(&active);
        for addr in &bundle.order {
            let a = bundle.registry.get(addr).expect("registered action");
            let scope_id = a.scope().id;
            let current = scopes.contains(&scope_id)
                || (editor.is_none() && screen_for_scope(scope_id) == Some(screen));
            let group = if current {
                0
            } else if scope_id.starts_with("everywhere") {
                1
            } else {
                2
            };
            let (name, scope) = bundle.label_en_ru(addr, lang);
            let bindings: Vec<_> = map
                .bindings_for(addr)
                .iter()
                .map(|b| format_chord(&b.chord))
                .collect();
            let keys = bindings.join("/");
            let state = a.evaluate(ctx);
            let switch = group == 2
                && screen_for_scope(scope_id).is_some()
                && editor.is_none()
                && ctx
                    .get::<WorkspaceActionCtx>()
                    .is_none_or(|c| !c.is_selector || a.capability() == Capability::Safe);
            // A dialog's key can mean something entirely different on its parent screen.
            let needs_pane = current
                && !scopes.contains(&scope_id)
                && !(diff && scope_id == "commit.diff")
                && !matches!(scope_id, "settings.keyboard" | "commit.tree_diff");
            let disabled =
                needs_pane || (!state.enabled && !switch) || (current && bindings.is_empty());
            let note = if needs_pane {
                bundle.shadow_note(addr, lang).unwrap_or_else(|| {
                    lang.tr(
                        "Open the indicated pane or dialog first",
                        "Сначала откройте нужную панель или диалог",
                    )
                    .into()
                })
            } else if current && bindings.is_empty() {
                lang.tr("No key assigned", "Клавиша не назначена").into()
            } else if disabled {
                state.reason.map(|r| r.to_string()).unwrap_or_default()
            } else if let Some(note) = bundle.shadow_note(addr, lang) {
                note
            } else if let Some(badge) = bundle.policy_badge(addr, lang) {
                badge.into()
            } else if a.capability() == Capability::Dangerous {
                lang.tr("asks for confirmation", "с подтверждением").into()
            } else if switch {
                lang.tr("Switch screen only", "Только переход к экрану")
                    .into()
            } else {
                String::new()
            };
            view.entries.push(Entry {
                addr: addr.clone(),
                name,
                scope,
                keys,
                defaults: bundle
                    .keymap
                    .bindings_for(addr)
                    .iter()
                    .map(|b| format_chord(&b.chord))
                    .collect::<Vec<_>>()
                    .join("/"),
                bindings,
                group,
                note,
                disabled: if host == ShortcutsHost::SettingsPage {
                    !bundle.is_rebindable(addr)
                } else {
                    disabled
                },
                modified: false,
                haystack: {
                    let mut terms = bundle.search_text_for(addr, map);
                    for &(id, group, name) in aliases::ACTIONS {
                        if group == addr.group() && name == addr.name() {
                            terms.push(' ');
                            terms.push_str(id);
                        }
                    }
                    terms.to_lowercase()
                },
            });
        }
        view.entries.sort_by_key(|e| e.group);
        view.filter();
        view
    }
    pub(super) fn filter(&mut self) {
        self.offset = 0;
        self.click = None;
        self.rows.clear();
        let q = self.query.trim().to_lowercase();
        let key = normalize_key_query(&self.query).map(|k| format_chord(&k));
        self.notice = press_keys::ambiguous(key.as_deref().unwrap_or(&q));
        let mut section = None;
        for (i, e) in self.entries.iter().enumerate() {
            if self.only_modified && !e.modified {
                continue;
            }
            if q.is_empty() {
                if section != Some(e.group) {
                    section = Some(e.group);
                    self.rows.push(Row::Heading(e.group));
                }
            } else {
                let bound = key.as_ref().is_some_and(|key| {
                    e.bindings.iter().any(|b| {
                        b == key || b.strip_prefix(key).is_some_and(|s| s.starts_with(' '))
                    })
                });
                if !bound && (self.press || !e.haystack.contains(&q)) {
                    continue;
                }
            }
            self.rows.push(Row::Item(i));
        }
        if !q.is_empty() {
            // Stable ties retain the authored order within each group.
            self.rows.sort_by_cached_key(|row| {
                let Row::Item(i) = row else { unreachable!() };
                let e = &self.entries[*i];
                let name = e.name.to_lowercase();
                let rank = if key.as_ref().is_some_and(|k| e.bindings.contains(k)) || name == q {
                    0
                } else if name.starts_with(&q) {
                    1
                } else {
                    2
                };
                (e.group, rank)
            });
        }
        self.selected = usize::from(matches!(self.rows.first(), Some(Row::Heading(_))));
    }
}
