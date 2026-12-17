specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use crate::commands::tree::tui::theme::Tier;
use ratatui_core::text::Line;
use std::hash::{DefaultHasher, Hash, Hasher};

#[derive(Default)]
pub(super) struct LogRenderCache {
    tree: Option<(u64, u64, UiLang, Arc<Vec<BranchTreeRow>>)>,
    badges: std::collections::HashMap<String, ((u64, Tier, u64), Vec<String>)>,
    #[cfg(test)]
    hits: usize,
}
impl LogScreenState {
    pub(super) fn install_refs(&mut self, refs: Option<LogRefsSnapshot>) {
        self.refs_rev = self.refs_rev.wrapping_add(1);
        self.refs = refs;
        let cache = self.render_cache.get_mut();
        cache.tree = None;
        cache.badges.clear();
    }
    pub(super) fn rows(&self, l: UiLang) -> Vec<BranchTreeRow> {
        self.shared_rows(l).as_ref().clone()
    }
    pub(super) fn shared_rows(&self, l: UiLang) -> Arc<Vec<BranchTreeRow>> {
        let mut keys: Vec<_> = self.collapsed.iter().collect();
        keys.sort_unstable();
        let mut hash = DefaultHasher::new();
        keys.hash(&mut hash);
        let key = (self.refs_rev, hash.finish(), l);
        {
            let cache = &mut *self.render_cache.borrow_mut();
            if let Some((rev, collapse, lang, rows)) = &cache.tree
                && (*rev, *collapse, *lang) == key
            {
                #[cfg(test)]
                {
                    cache.hits += 1;
                }
                return rows.clone();
            }
        }
        let rows = Arc::new(
            self.branch_tree_model
                .as_ref()
                .map(|m| m.visible_rows(&self.collapsed, "", l))
                .unwrap_or_default(),
        );
        self.render_cache.borrow_mut().tree = Some((key.0, key.1, key.2, rows.clone()));
        rows
    }
    pub(super) fn badges(&self, oid: &str, budget: u16, extra: bool, t: &Theme) -> String {
        let Some(snapshot) = &self.refs else {
            return String::new();
        };
        let Some(refs) = snapshot.by_oid.get(oid) else {
            return String::new();
        };
        // Place badges can be refreshed in place between snapshot installs.
        let mut h = DefaultHasher::new();
        snapshot.head_branch.hash(&mut h);
        for r in refs {
            (
                std::mem::discriminant(&r.kind),
                &r.short_name,
                &r.place_badge,
            )
                .hash(&mut h);
        }
        let key = (self.refs_rev, t.tier(), h.finish());
        {
            let cache = &mut *self.render_cache.borrow_mut();
            if let Some((old, labels)) = cache.badges.get(oid)
                && *old == key
            {
                #[cfg(test)]
                {
                    cache.hits += 1;
                }
                return fit(labels, budget, extra, t);
            }
        }
        let head = refs.iter().find(|r| r.kind == LogRefKind::Head);
        let attached = snapshot.head_branch.is_some()
            || head.is_some_and(|h| {
                h.place_badge.is_some()
                    && refs.iter().any(|r| {
                        r.kind == LogRefKind::LocalBranch && r.place_badge == h.place_badge
                    })
            });
        let mut labels = Vec::new();
        let mut ordered: Vec<_> = refs.iter().collect();
        ordered.sort_by_key(|r| match r.kind {
            LogRefKind::LocalBranch
                if snapshot.head_branch.as_ref() == Some(&r.short_name)
                    || head.is_some_and(|h| {
                        h.place_badge.is_some() && h.place_badge == r.place_badge
                    }) =>
            {
                0
            }
            LogRefKind::LocalBranch => 1,
            LogRefKind::Head => 3,
            _ => 2,
        });
        for r in ordered {
            let name = &r.short_name;
            let label = match r.kind {
                LogRefKind::Head if attached => continue,
                LogRefKind::Head => "HEAD".into(),
                LogRefKind::Tag if t.tier() == Tier::T0 => format!("#{name}"),
                LogRefKind::Tag => format!("◇ {name}"),
                _ => {
                    let place = r.place_badge.as_ref().or_else(|| {
                        head.filter(|_| {
                            r.kind == LogRefKind::LocalBranch
                                && snapshot.head_branch.as_ref() == Some(name)
                        })
                        .and_then(|h| h.place_badge.as_ref())
                    });
                    place.map_or_else(|| name.clone(), |p| format!("{name} {p}"))
                }
            };
            labels.push(label);
        }

        let result = fit(&labels, budget, extra, t);
        self.render_cache
            .borrow_mut()
            .badges
            .insert(oid.into(), (key, labels));
        result
    }
    #[cfg(test)]
    pub(crate) fn cache_hits_for_test(&self) -> usize {
        self.render_cache.borrow().hits
    }
    #[cfg(test)]
    pub(crate) fn seed_for_cache_test(&mut self) {
        let repo = tests_screen::repo();
        tests_screen::git(repo.path(), &["tag", "release"]);
        self.load_sync_for_test(repo.path());
        self.branches_open = Some(true);
    }
}
fn fit(labels: &[String], budget: u16, extra: bool, t: &Theme) -> String {
    for count in (1..=labels.len().min(if extra { 2 } else { 1 })).rev() {
        let more = labels.len() - count;
        let suffix = if more == 0 {
            String::new()
        } else {
            format!("+{more} ")
        };
        let mut out = String::new();
        for name in &labels[..count] {
            out.push_str(&format!("[{name}] "));
        }
        out.push_str(&suffix);
        if Line::raw(&out).width() <= budget as usize {
            return out;
        }
        if count == 1 && budget as usize >= suffix.len() + 7 {
            return format!(
                "[{}] {suffix}",
                ellipsize(&labels[0], budget - suffix.len() as u16 - 3, t)
            );
        }
    }
    String::new()
}

#[test]
fn branch_tree_hit_and_collapse() {
    let mut state = LogScreenState::default();
    state.seed_for_cache_test();
    let rows = state.shared_rows(UiLang::En);
    let hits = state.cache_hits_for_test();
    assert!(Arc::ptr_eq(&rows, &state.shared_rows(UiLang::En)));
    assert_eq!(state.cache_hits_for_test(), hits + 1);
    state.collapsed.insert(rows[0].key.clone());
    assert!(!Arc::ptr_eq(&rows, &state.shared_rows(UiLang::En)));
}
#[test]
fn badges_fit_each_budget_and_refresh_on_same_oid() {
    let mut state = LogScreenState::default();
    state.seed_for_cache_test();
    let oid = state.commits[0].oid.clone();
    let theme = Theme::default();
    let wide = state.badges(&oid, u16::MAX, true, &theme);
    assert!(wide.contains("main") && wide.contains("release"));
    let hits = state.cache_hits_for_test();
    assert_eq!(state.badges(&oid, 2, false, &theme), "");
    assert_eq!(state.cache_hits_for_test(), hits + 1);
    assert_ne!(state.badges(&oid, u16::MAX, false, &theme), wide);
    let mut refs = state.refs.take().unwrap();
    refs.head_branch = None;
    refs.by_oid
        .get_mut(&oid)
        .unwrap()
        .retain(|r| r.kind == LogRefKind::Head);
    state.accept(state.query_gen, Reply::Refs(refs));
    assert_eq!(state.badges(&oid, 80, true, &theme), "[HEAD] ");
}
