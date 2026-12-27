#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL");
use super::{
    super::tui_store::TuiStoreLayout,
    pane::{PaneViewMode::*, SortKey::*},
    *,
};
use ratatui_crossterm::crossterm::event::{KeyCode as K, KeyModifiers as M};
pub(super) enum MenuDispatch {
    Key(K, M),
    Shell(K, M),
    Launch(std::process::Command),
}
use super::super::slot_engine::actions::{ActionContext, resolve_actions};
const PANEL: &str = "Full Brief Long Name Ext Size MTime Unsorted Reverse";
const ITEMS: [&str; 8] = [
    PANEL,
    "View Edit Copy RenMov Mkdir Delete Chmod Symlink Hardlink",
    "History Hotlist Refresh QuickView Info Compare Find Panelize DiffPair",
    "Hidden Reverse ExternalMd",
    PANEL,
    "View Edit Agent Refresh",
    "",
    "Add",
];
pub(super) const TITLES: [&str; 9] = [
    "Left",
    "File",
    "Command",
    "Options",
    "Right",
    "User Menu",
    "History",
    "Hotlist",
    "Slot",
];
pub(super) fn labels(tab: usize, paths: &[PathBuf]) -> Vec<String> {
    labels_for_lang(tab, paths, crate::commands::tg_i18n::UiLang::En)
}
pub(super) fn labels_for_lang(
    tab: usize,
    paths: &[PathBuf],
    lang: crate::commands::tg_i18n::UiLang,
) -> Vec<String> {
    if tab == 8 {
        return resolve_actions(ActionContext::default())
            .iter()
            .map(|a| {
                format!(
                    "{} {} {}",
                    a.shortcut,
                    lang.tr(a.label_en, a.label_ru),
                    a.vwt_rule_note.unwrap_or("")
                )
            })
            .collect();
    }
    ITEMS[tab]
        .split_whitespace()
        .map(String::from)
        .chain(paths.iter().map(|p| p.display().to_string()))
        .chain((tab < 6).then_some("Slot".into()))
        .collect()
}
impl FileManagerWidget {
    pub(super) fn menu(&mut self, tab: usize) {
        let paths = match tab {
            5 => self
                .launchers
                .iter()
                .map(|l| PathBuf::from(&l.label))
                .collect(),
            6 => self.panes[self.focus].history.clone(),
            7 => hotlist::load(TuiStoreLayout::discover(), None).unwrap_or_default(),
            _ => vec![],
        };
        self.modal = Modal::Menu(tab, 0, paths);
    }
    pub(super) fn menu_key(&mut self, key: K) -> Option<MenuDispatch> {
        let Modal::Menu(tab, row, paths) = &mut self.modal else {
            return None;
        };
        let items = labels(*tab, paths);
        if items.is_empty() && key != K::Esc {
            return None;
        }
        match key {
            K::Left | K::Right if *tab < 5 => {
                *tab = (*tab + if key == K::Left { 4 } else { 1 }) % 5;
                *row = 0;
            }
            K::Down => *row = (*row + 1) % items.len(),
            K::Up => *row = (*row + items.len() - 1) % items.len(),
            K::Esc => self.modal = Modal::None,
            K::Enter => {
                let (t, r) = (*tab, *row);
                let p = &mut self.panes[if t == 0 {
                    0
                } else if t == 4 && self.mode == FileManagerMode::DualPane {
                    1
                } else {
                    self.focus
                }];
                let path = paths.get(r.saturating_sub(usize::from(t == 7))).cloned();
                self.modal = Modal::None;
                if t == 5
                    && let Some(l) = self.launchers.get(r.wrapping_sub(4))
                {
                    return Some(MenuDispatch::Launch(l.command(&p.selected()?.0)?));
                }
                if t == 8 {
                    let key = resolve_actions(ActionContext::default())[r].id.key();
                    return Some(
                        if key.modifiers == M::SHIFT && matches!(key.code, K::Char('1'..='3')) {
                            MenuDispatch::Shell(key.code, key.modifiers)
                        } else {
                            MenuDispatch::Key(key.code, key.modifiers)
                        },
                    );
                }
                match items[r].as_str() {
                    "Slot" => self.menu(8),
                    _ if t == 6 || t == 7 && r > 0 => p.enter(path?),
                    "Add" => {
                        if let Err(e) =
                            hotlist::load(TuiStoreLayout::discover(), Some(p.root.clone()))
                        {
                            self.status = e.to_string()
                        }
                    }
                    "Full" | "Brief" | "Long" => p.view = [Full, Brief, Long][r],
                    "Reverse" => {
                        p.sort_rev = !p.sort_rev;
                        p.sort_rows()
                    }
                    _ if t == 0 || t == 4 => {
                        p.sort = [Name, Ext, Size, MTime, Unsorted][r - 3];
                        p.sort_rows()
                    }
                    "ExternalMd" => {
                        self.prefer_external_md = !self.prefer_external_md;
                        self.status = format!(
                            "External Markdown editor: {}",
                            if self.prefer_external_md() {
                                "ON"
                            } else {
                                "OFF"
                            }
                        );
                    }
                    "Chmod" | "Symlink" | "Hardlink" => self.attributes(['c', 's', 'l'][r - 6]),
                    "Find" => self.find(),
                    "Panelize" => self.open_panelize(),
                    "DiffPair" => self.open_diff_for_selected_pair(),
                    "History" => self.menu(6),
                    "Hotlist" => self.menu(7),
                    "Compare" => self.compare_folders(viewer::viewer_diff::CompareMode::Quick),
                    "Refresh" => self.refresh(),
                    "QuickView" | "Info" => self.preview = Some(if r == 3 { 'q' } else { 'i' }),
                    "Hidden" => return Some(MenuDispatch::Key(K::Char('.'), M::NONE)),
                    "Agent" => return Some(MenuDispatch::Key(K::Char('a'), M::NONE)),
                    _ => return Some(MenuDispatch::Key(K::F(3 + r as u8), M::NONE)),
                }
            }
            _ => {}
        }
        None
    }
}
