//! Local browse actions use catalog evidence, never the project or registry root as a fallback.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-WORKTREES");
use super::super::{NavIntent, Screen, Theme};
use super::{
    Pane, ReposState,
    data::{PackageRow, RepoEntry},
};
use ratatui_core::text::Span;
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use std::path::Path;
impl ReposState {
    fn local_path(&self, r: &RepoEntry, p: &PackageRow) -> Option<&Path> {
        self.local_paths.get(&r.name)?.path(r, p)
    }
    pub(super) fn local_marker(
        &self,
        r: &RepoEntry,
        p: &PackageRow,
        theme: &Theme,
    ) -> Option<Span<'static>> {
        let path = self.local_path(r, p)?;
        self.checkouts.marker(path, theme)
    }
    fn local_selection(&self) -> Option<&Path> {
        if self.cherry_pick.is_some() || self.searching || self.preview.full {
            return None;
        }
        if let Some(card) = self.profile.card.as_ref() {
            return (self.navigable_card() && card.clean_local_view())
                .then(|| self.local_path(card.repo(), card.package()))
                .flatten();
        }
        if self.captures_keys() || self.pane != Pane::Packages {
            return None;
        }
        self.local_path(
            self.selected_repo()?,
            self.visible_packages().get(self.package_selection)?,
        )
    }
    pub(in crate::commands::workspace_tui) fn update_local_hint(&mut self, theme: &Theme) {
        let files = self.shortcut("files", "f");
        let worktrees = self.shortcut("worktrees", "w");
        let hint = self.local_selection().map(|p| {
            self.checkouts
                .marker(p, theme)
                .map(|s| {
                    Span::styled(
                        format!("{} [{worktrees}] Worktrees · [{files}] Files · ", s.content),
                        s.style,
                    )
                })
                .unwrap_or_else(|| Span::raw(format!("[{files}] Files · ")))
        });
        if let Some(c) = self.profile.card.as_mut() {
            c.local_hint = hint;
        }
    }
    pub(in crate::commands::workspace_tui) fn local_jump(
        &self,
        key: KeyEvent,
    ) -> Option<(Screen, NavIntent)> {
        let key = self.keys.event(key, |a| {
            a.group() == super::bindings::GROUP && matches!(a.name(), "files" | "worktrees")
        })?;
        if key.kind != KeyEventKind::Press || key.modifiers != KeyModifiers::NONE {
            return None;
        }
        match key.code {
            KeyCode::Char('f') => Some((
                Screen::Files,
                NavIntent::OpenFiles {
                    left: self.local_selection()?.into(),
                    right: None,
                },
            )),
            KeyCode::Char('w') => Some((
                Screen::Worktrees,
                self.checkouts.containing(self.local_selection()?)?.intent(),
            )),
            _ => None,
        }
    }
}

#[cfg(test)]
impl ReposState {
    pub(in crate::commands::workspace_tui) fn local_fixture(root: &Path) -> anyhow::Result<Self> {
        use super::data::{RepoKind, load_indexed};
        let mut r = super::profile_nav_fixture(false).repos.remove(0);
        r.root = root.into();
        let (rows, index) = load_indexed(&r, true, false)?;
        assert_eq!(rows.len(), 1);
        for kind in [
            RepoKind::Git,
            RepoKind::SpotPlain,
            RepoKind::SpotEncrypted,
            RepoKind::SpotRaw,
        ] {
            let mut remote = r.clone();
            remote.kind = kind;
            assert!(index.path(&remote, &rows[0]).is_none());
        }
        let name = r.name.clone();
        let mut state = Self::synthetic(vec![r], vec![(name.clone(), rows)]);
        state.local_paths.insert(name, index);
        state.pane = Pane::Packages;
        Ok(state)
    }
}
