#![deny(unsafe_code)]
//! In-session universal search model. Providers supply data; the shell executes targets.
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

mod catalog;
use super::Screen;
pub(super) use catalog::CatalogAction;
pub(crate) use catalog::EditorCommand;
use std::path::PathBuf;
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum WorktreeView {
    List,
    Bricks,
    Treemap,
}

#[derive(Debug, Clone, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Action {
    Catalog(CatalogAction),
    ReturnPrevious,
    WorktreeRecover,
    KeyboardAssistant,
    TerminalKeyProbe,
    SlotOpenDual,
    SlotRelabel,
    SlotPurge,
    SlotMoreColumns,
    SlotFewerColumns,
    SlotVirtualPlaces,
    Publish,
    Create,
    Add,
    Gc,
    Sync,
    Refresh,
    Login,
    StartDaemon,
    StopDaemon,
    Palette,
    Language,
    Open(Screen),
    ToggleShellMode,
    SetWorktreeView(WorktreeView),
    ToggleWorktreeFamily,
    ToggleWorktreeColor,
    ToggleWorktreeTreemapMetric,
    WorktreeNewChild,
    Sort,
    Shape,
    Mode,
}

impl PartialEq for Action {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            // Old Zen recents refer to the same global command.
            (Self::ToggleShellMode, Self::Catalog(e))
            | (Self::Catalog(e), Self::ToggleShellMode) => {
                e.addr.group() == "core" && e.addr.name() == "zen"
            }
            (Self::Catalog(a), Self::Catalog(b)) => a == b,
            (Self::Open(a), Self::Open(b)) => a == b,
            (Self::SetWorktreeView(a), Self::SetWorktreeView(b)) => a == b,
            _ => std::mem::discriminant(self) == std::mem::discriminant(other),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", content = "target", rename_all = "snake_case")]
pub(crate) enum Target {
    Agent(super::agents_search::Identity),
    Repo {
        repo: String,
        scope: String,
    },
    Package {
        repo: String,
        scope: String,
        coordinate: String,
    },
    Telegram {
        account: Option<String>,
        repo: Option<String>,
    },
    Torrent {
        info_hash: String,
    },
    Setting {
        page: String,
        key: Option<String>,
    },
    Tree(String),
    Worktree {
        common_dir: PathBuf,
        path: PathBuf,
    },
    Dir {
        path: PathBuf,
    },
    Contrib {
        area: String,
        package: Option<String>,
    },
    Action(Action),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Category {
    Agents,
    Worktree,
    Dir,
    Package,
    Repo,
    Telegram,
    Setting,
    Tree,
    Contrib,
    Action,
}

impl Category {
    pub(crate) fn screen(self) -> Option<Screen> {
        match self {
            Self::Agents => Some(Screen::Agents),
            Self::Worktree => Some(Screen::Worktrees),
            Self::Dir => Some(Screen::Files),
            Self::Package | Self::Repo => Some(Screen::Repos),
            Self::Telegram => Some(Screen::Network),
            Self::Setting => Some(Screen::Settings),
            Self::Tree => Some(Screen::Tree),
            Self::Contrib => Some(Screen::Contribute),
            Self::Action => None,
        }
    }

    pub(crate) const fn badge(self) -> &'static str {
        match self {
            Self::Agents => super::agents_search::BADGE,
            Self::Worktree => "WT",
            Self::Dir => "DIR",
            Self::Package => "PKG",
            Self::Repo => "REPO",
            Self::Telegram => "TG",
            Self::Setting => "SET",
            Self::Tree => "TREE",
            Self::Contrib => "CONTRIB",
            Self::Action => "ACT",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Item {
    pub title: String,
    pub subtitle: String,
    pub aliases: Vec<String>,
    pub category: Category,
    pub target: Target,
}

#[derive(Debug, Clone)]
pub(crate) struct Match {
    pub item: Item,
    pub score: i64,
    /// UTF-8 byte ranges in the original title, always on character boundaries.
    pub highlights: Vec<(usize, usize)>,
    pub recent: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Activation {
    Primary,
    Alternate,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SearchOutcome {
    Ignored,
    Changed,
    Closed,
    Selected {
        target: Target,
        activation: Activation,
    },
}

pub(crate) struct SearchState {
    pub is_open: bool,
    pub(super) agents: super::agents_bridge::Provider,
    pub(super) checkouts: super::search_worktrees::CheckoutIndex,
    pub query: String,
    pub(super) palette_session: u64,
    pub(super) query_seq: u64,
    pub(super) supplemental: Vec<Target>,
    pub editor_context: bool,
    pub context: Screen,
    /// None denotes All; Tree is omitted when no project is open.
    pub tabs: Vec<Option<Category>>,
    pub tab_idx: usize,
    pub selected: usize,
    pub matches: Vec<Match>,
    items: Vec<Item>,
    fallbacks: Vec<Item>,
    pub(super) recents: Vec<Target>,
}

impl Default for SearchState {
    fn default() -> Self {
        Self {
            is_open: false,
            agents: Default::default(),
            checkouts: Default::default(),
            query: String::new(),
            palette_session: 0,
            query_seq: 0,
            supplemental: Vec::new(),
            editor_context: false,
            context: Screen::Tree,
            tabs: vec![None],
            tab_idx: 0,
            selected: 0,
            matches: Vec::new(),
            items: Vec::new(),
            fallbacks: Vec::new(),
            recents: Vec::new(),
        }
    }
}

impl SearchState {
    pub(crate) fn open(&mut self, context: Screen, has_tree: bool, items: Vec<Item>) {
        self.palette_session = self.palette_session.wrapping_add(1);
        self.supplemental.clear();
        self.fallbacks.clear();
        self.context = context;
        self.items = items;
        self.query.clear();
        self.selected = 0;
        self.tab_idx = 0;
        self.tabs = vec![
            None,
            Some(Category::Package),
            Some(Category::Repo),
            Some(Category::Telegram),
            Some(Category::Setting),
            Some(Category::Contrib),
            Some(Category::Worktree),
            Some(Category::Dir),
        ];
        if has_tree {
            self.tabs.push(Some(Category::Tree));
        }
        self.tabs.push(Some(Category::Agents));
        self.tabs.push(Some(Category::Action));
        self.is_open = true;
        self.refresh();
    }

    pub(crate) fn is_open(&self) -> bool {
        self.is_open
    }

    /// Refresh asynchronously loaded providers without disturbing the current search.
    pub(crate) fn replace_items(&mut self, items: Vec<Item>) {
        let selected = self.selected_item().map(|item| item.target.clone());
        let old_index = self.selected;
        self.items = items;
        self.refresh();
        self.selected = selected
            .and_then(|target| {
                self.matches
                    .iter()
                    .position(|hit| hit.item.target == target)
            })
            .unwrap_or(old_index.min(self.matches.len().saturating_sub(1)));
    }

    pub(crate) fn selected_item(&self) -> Option<&Item> {
        self.matches.get(self.selected).map(|hit| &hit.item)
    }

    pub(crate) fn handle(&mut self, key: KeyEvent) -> SearchOutcome {
        if !self.is_open || key.kind != KeyEventKind::Press {
            return SearchOutcome::Ignored;
        }
        match key.code {
            KeyCode::Esc => {
                self.close();
                return SearchOutcome::Closed;
            }
            KeyCode::Enter => {
                if let Some(item) = self.selected_item().cloned() {
                    let activation = match key.modifiers {
                        KeyModifiers::NONE => Activation::Primary,
                        KeyModifiers::ALT => Activation::Alternate,
                        _ => return SearchOutcome::Ignored,
                    };
                    return SearchOutcome::Selected {
                        target: item.target,
                        activation,
                    };
                }
            }
            KeyCode::Tab | KeyCode::BackTab => {
                let reverse =
                    key.code == KeyCode::BackTab || key.modifiers.contains(KeyModifiers::SHIFT);
                self.tab_idx = if reverse {
                    (self.tab_idx + self.tabs.len() - 1) % self.tabs.len()
                } else {
                    (self.tab_idx + 1) % self.tabs.len()
                };
                self.selected = 0;
                self.refresh();
            }
            KeyCode::Up => self.selected = self.selected.saturating_sub(1),
            KeyCode::Down => {
                self.selected = (self.selected + 1).min(self.matches.len().saturating_sub(1));
            }
            KeyCode::Home => self.selected = 0,
            KeyCode::End => self.selected = self.matches.len().saturating_sub(1),
            KeyCode::PageUp => self.selected = self.selected.saturating_sub(10),
            KeyCode::PageDown => {
                self.selected = (self.selected + 10).min(self.matches.len().saturating_sub(1));
            }
            KeyCode::Backspace => {
                self.query_seq = self.query_seq.wrapping_add(1);
                self.supplemental.clear();
                self.query.pop();
                self.selected = 0;
                self.refresh();
            }
            KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.query_seq = self.query_seq.wrapping_add(1);
                self.supplemental.clear();
                self.query.clear();
                self.selected = 0;
                self.refresh();
            }
            KeyCode::Char(ch)
                if !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
            {
                self.query_seq = self.query_seq.wrapping_add(1);
                self.supplemental.clear();
                self.query.push(ch);
                self.selected = 0;
                self.refresh();
            }
            _ => return SearchOutcome::Ignored,
        }
        SearchOutcome::Changed
    }

    pub(super) fn accept(&mut self, target: Target) {
        self.recents.retain(|old| *old != target);
        self.recents.insert(0, target);
        self.recents.truncate(8);
        self.close();
    }
    pub(super) fn close(&mut self) {
        self.is_open = false;
        self.palette_session = self.palette_session.wrapping_add(1);
    }
    pub(super) fn mouse_tab(&mut self, index: usize) {
        if index < self.tabs.len() {
            self.tab_idx = index;
            self.selected = 0;
            self.refresh();
        }
    }
    fn refresh(&mut self) {
        let scope = self.tabs.get(self.tab_idx).copied().flatten();
        let empty = self.query.trim().is_empty();
        let action_query = catalog::Query::new(&self.query);
        let tokens: Vec<_> = self.query.split_whitespace().collect();
        self.matches = self
            .items
            .iter()
            .filter(|item| scope.is_none_or(|cat| cat == item.category))
            .filter_map(|item| {
                let (score, highlights) = if item.category == Category::Action && !empty {
                    action_query.matches(item)
                } else {
                    match_item(item, &tokens)
                }
                .or_else(|| {
                    (item.category != Category::Action && self.supplemental.contains(&item.target))
                        .then(|| (i64::MIN, Vec::new()))
                })?;
                Some(Match {
                    item: item.clone(),
                    score,
                    highlights,
                    recent: self.recents.contains(&item.target),
                })
            })
            .collect();
        if scope.is_none_or(|s| s == Category::Agents) {
            self.matches.extend(self.agents.rank(&self.query));
        }
        let context = self.context;
        let recents = &self.recents;
        let editor = self.editor_context;
        self.matches.sort_by(|a, b| {
            let contextual = |hit: &Match| {
                if editor {
                    hit.item.catalog().is_some_and(|e| e.editor.is_some())
                } else {
                    hit.item.category.screen() == Some(context)
                }
            };
            let recent_rank = |hit: &Match| {
                recents
                    .iter()
                    .position(|old| *old == hit.item.target)
                    .unwrap_or(usize::MAX)
            };
            if empty && editor {
                let rank = |hit: &Match| {
                    hit.item.catalog().and_then(|e| {
                        e.editor.as_ref().map(|cmd| {
                            (
                                cmd.shortcut.is_empty() || cmd.ribbon_path.is_empty(),
                                e.addr.group() == "vibe.editor.shell",
                            )
                        })
                    })
                };
                contextual(b)
                    .cmp(&contextual(a))
                    .then_with(|| recent_rank(a).cmp(&recent_rank(b)))
                    .then_with(|| rank(a).cmp(&rank(b)))
            } else if empty {
                recent_rank(a)
                    .cmp(&recent_rank(b))
                    .then_with(|| contextual(b).cmp(&contextual(a)))
                    .then_with(|| {
                        (b.item.category == Category::Action)
                            .cmp(&(a.item.category == Category::Action))
                    })
            } else {
                b.score
                    .cmp(&a.score)
                    .then_with(|| contextual(b).cmp(&contextual(a)))
            }
        });
        // Query shortcuts follow every ranked result, even after provider refreshes.
        self.matches.extend(
            self.fallbacks
                .iter()
                .filter(|item| {
                    item.title == self.query && scope.is_none_or(|cat| cat == item.category)
                })
                .map(|item| Match {
                    item: item.clone(),
                    score: i64::MIN,
                    highlights: vec![],
                    recent: false,
                }),
        );
    }
}

fn match_item(item: &Item, tokens: &[&str]) -> Option<(i64, Vec<(usize, usize)>)> {
    let mut total = 0;
    let mut highlights = Vec::new();
    for token in tokens {
        let title_match = fuzzy(&item.title, token);
        let mut best = title_match.as_ref().map(|(score, _)| *score + 40);
        for field in std::iter::once(&item.subtitle).chain(item.aliases.iter()) {
            if let Some((score, _)) = fuzzy(field, token) {
                best = Some(best.map_or(score, |old| old.max(score)));
            }
        }
        total += best?;
        if let Some((_, ranges)) = title_match {
            highlights.extend(ranges);
        }
    }
    highlights.sort_unstable();
    highlights.dedup();
    Some((total, highlights))
}

/// Unicode-aware subsequence scoring with contiguous and word-boundary rewards.
/// Lowercase expansions retain source byte offsets (e.g. dotted capital I).
fn fuzzy(text: &str, query: &str) -> Option<(i64, Vec<(usize, usize)>)> {
    let needle: Vec<_> = query.chars().flat_map(char::to_lowercase).collect();
    if needle.is_empty() {
        return Some((0, Vec::new()));
    }
    let mut chars = Vec::new();
    let mut boundary = true;
    for (offset, ch) in text.char_indices() {
        for folded in ch.to_lowercase() {
            chars.push((folded, offset, offset + ch.len_utf8(), boundary));
        }
        boundary = !ch.is_alphanumeric();
    }
    // Dynamic programming keeps the strongest path ending at each character;
    // a greedy subsequence can miss a later contiguous match entirely.
    type Path = (i64, Vec<(usize, usize)>);
    let mut previous: Vec<Option<Path>> = vec![None; chars.len()];
    for (part, wanted) in needle.iter().enumerate() {
        let mut current: Vec<Option<Path>> = vec![None; chars.len()];
        let mut best_prefix: Option<Path> = None;
        for (index, &(ch, start, end, word)) in chars.iter().enumerate() {
            if ch == *wanted {
                let reward = 10 + if word { 8 } else { 0 };
                let candidate = if part == 0 {
                    Some((reward - index as i64, Vec::new()))
                } else {
                    let contiguous = index
                        .checked_sub(1)
                        .and_then(|i| previous[i].as_ref())
                        .map(|(score, path)| (*score + reward + 12, path.clone()));
                    let gap = best_prefix
                        .as_ref()
                        .map(|(score, path)| (*score + reward - index as i64, path.clone()));
                    match (contiguous, gap) {
                        (Some(a), Some(b)) => Some(if a.0 >= b.0 { a } else { b }),
                        (a, b) => a.or(b),
                    }
                };
                current[index] = candidate.map(|(score, mut path)| {
                    path.push((start, end));
                    (score, path)
                });
            }
            if let Some((score, path)) = &previous[index] {
                let adjusted = *score + index as i64;
                if best_prefix.as_ref().is_none_or(|best| adjusted > best.0) {
                    best_prefix = Some((adjusted, path.clone()));
                }
            }
        }
        previous = current;
    }
    previous
        .into_iter()
        .flatten()
        .max_by_key(|(score, _)| *score)
        .map(|(score, mut path)| {
            path.dedup();
            (score, path)
        })
}

#[cfg(test)]
#[path = "search_everywhere_tests.rs"]
mod tests;

#[cfg(test)]
mod registry_tests;
