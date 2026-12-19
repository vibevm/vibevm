#![deny(unsafe_code)]
//! Coordinates are resolved on state changes; rendering borrows the cached projection.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use ratatui_core::text::Span;
use slot_engine::SlotRootAnchor;
use std::path::Path;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct HeaderCoords {
    pub repo_name: String,
    pub place_label: String,
    pub branch: String,
    pub rel_path: String,
}
#[derive(Default)]
pub(super) struct HeaderCoordsCache {
    coords: HeaderCoords,
    pub(super) slot_anchor: Option<SlotRootAnchor>,
    pub(super) tree_badge: Option<search_worktrees::Checkout>,
}
impl HeaderCoordsCache {
    pub(super) fn get(&self) -> &HeaderCoords {
        &self.coords
    }
}
fn basename(path: &Path) -> String {
    repos::safe_text(&path.file_name().unwrap_or_default().to_string_lossy())
}
fn repo_name(common: &Path) -> String {
    common.parent().map(basename).unwrap_or_default()
}
impl HeaderCoords {
    pub(super) fn format_line(&self, ascii: bool, max_width: usize) -> String {
        let place = if self.place_label == self.branch || self.branch.is_empty() {
            self.place_label.clone()
        } else if self.place_label.is_empty() || self.place_label == self.repo_name {
            self.branch.clone()
        } else {
            format!("{} : {}", self.place_label, self.branch)
        };
        let parts = [&self.repo_name, &place, &self.rel_path];
        let joined = parts
            .into_iter()
            .filter(|s| !s.is_empty())
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join(if ascii { " > " } else { " ▸ " });
        let mut out = String::new();
        let mut width = 0;
        for ch in format!(" {joined}").chars() {
            let w = Span::raw(ch.to_string()).width();
            if width + w > max_width {
                break;
            }
            out.push(ch);
            width += w;
        }
        out.truncate(out.trim_end_matches([' ', ':', '▸', '>']).len());
        out
    }
}
impl WorkspaceApp {
    pub(crate) fn set_slot_header_anchor(&mut self, anchor: Option<SlotRootAnchor>) {
        self.header_coords.slot_anchor = anchor;
        self.refresh_header_coords();
    }
    pub(super) fn refresh_header_coords(&mut self) {
        self.header_coords.tree_badge = self.checkouts.containing(&self.root).cloned();
        let resolve = |path: &Path| {
            if let Some(row) = self.checkouts.containing(path) {
                HeaderCoords {
                    repo_name: repo_name(&row.common),
                    place_label: self.checkouts.place_display_label(row),
                    branch: if row.branch.is_empty() {
                        "detached".into()
                    } else {
                        row.branch.clone()
                    },
                    rel_path: repos::safe_text(
                        &path
                            .strip_prefix(&row.path)
                            .unwrap_or(Path::new(""))
                            .to_string_lossy(),
                    ),
                }
            } else {
                HeaderCoords {
                    repo_name: basename(path),
                    ..Default::default()
                }
            }
        };
        self.header_coords.coords = if matches!(self.active, Screen::Worktrees | Screen::Branches)
            && let Some(anchor) = self.header_coords.slot_anchor.as_ref().or_else(|| {
                if self.active == Screen::Branches {
                    return self.branches.active_root_anchor();
                }
                self.worktrees
                    .common_dir()
                    .map(|_| self.worktrees.active_root_anchor())
            }) {
            match anchor {
                SlotRootAnchor::RepoRoot {
                    common_dir,
                    repo_name: name,
                } => HeaderCoords {
                    repo_name: if name.is_empty() {
                        repo_name(common_dir)
                    } else {
                        repos::safe_text(name)
                    },
                    ..Default::default()
                },
                SlotRootAnchor::PlaceNode {
                    common_dir,
                    place_label,
                    branch,
                    ..
                } => HeaderCoords {
                    repo_name: repo_name(common_dir),
                    place_label: repos::safe_text(place_label),
                    branch: repos::safe_text(
                        branch
                            .as_deref()
                            .filter(|s| !s.is_empty())
                            .unwrap_or("detached"),
                    ),
                    rel_path: String::new(),
                },
                SlotRootAnchor::BranchNode {
                    common_dir, name, ..
                } => HeaderCoords {
                    repo_name: repo_name(common_dir),
                    branch: repos::safe_text(name),
                    ..Default::default()
                },
                SlotRootAnchor::Directory { path } => resolve(path),
            }
        } else {
            resolve(match self.active {
                Screen::Files => self.files.active_root(),
                Screen::Worktrees if self.embedded_focused() => self.embedded_files.active_root(),
                _ => &self.root,
            })
        };
    }
}
pub(super) fn draw_stub_screen(
    area: Rect,
    buf: &mut Buffer,
    theme: &Theme,
    lang: UiLang,
    screen: Screen,
) {
    use crate::commands::tree::tui::ui::system::{empty::EmptyState, style::SystemStyle, wrap};
    let description = screen.stub_description(lang).unwrap_or("");
    let style = SystemStyle(theme);
    let text = if style.mono() {
        wrap::display(description, style.tier()).replace("⇧", "Shift+")
    } else {
        description.to_owned()
    };
    EmptyState::paint(area, &text, None, theme, buf);
}
