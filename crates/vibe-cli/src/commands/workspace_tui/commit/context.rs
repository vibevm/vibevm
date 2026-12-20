#![deny(unsafe_code)]
use super::*;
impl CommitScreenState {
    pub(super) fn context_line(&self, width: u16, theme: &Theme, lang: UiLang) -> String {
        let Some(s) = &self.snapshot else {
            return lang.tr("Loading…", "Загрузка…").into();
        };
        if self.busy
            && self
                .busy_since
                .is_some_and(|t| t.elapsed().as_millis() >= 150)
        {
            return lang.tr("Updating index…", "Обновление индекса…").into();
        }
        let ascii = theme.tier() == Tier::T0;
        if self.focus == CommitFocus::Diff
            && let Some(n) = &self.narrow_notice
        {
            let status = if ascii {
                n.replace(['«', '»'], "\"").replace('—', "-")
            } else {
                n.clone()
            };
            let base = format!(
                "{} : {}",
                clean_text(s.context_place_label()),
                clean_text(s.repo.branch.as_deref().unwrap_or("HEAD"))
            );
            let room = (width as usize).saturating_sub(Line::raw(&base).width() + 2);
            let status = if Line::raw(&status).width() > room {
                status
                    .replace("Вид «рядом» не помещается:", "Рядом:")
                    .replace("Вид \"рядом\" не помещается:", "Рядом:")
                    .replace("Side-by-side does not fit:", "Side-by-side:")
            } else {
                status
            };
            let status = crate::commands::tree::tui::ui::system::wrap::truncate_tail(
                &status,
                room,
                theme.tier(),
            );
            let gap = 2 + room.saturating_sub(Line::raw(&status).width());
            return format!("{base}{}{status}", " ".repeat(gap));
        }
        if let Some(rebase) = self.interactive() {
            let place = if s.place_id.is_empty() {
                s.context_place_label()
            } else {
                &s.place_id
            };
            return format!(
                "{} : {} {} {}",
                clean_text(place),
                clean_text(&rebase.branch),
                if ascii { "|" } else { "·" },
                lang.tr("rebasing", "перебазирование")
            );
        }
        let base = format!(
            "{} : {}",
            clean_text(s.context_place_label()),
            clean_text(s.repo.branch.as_deref().unwrap_or("HEAD"))
        );
        let mode = if self.staging() {
            lang.tr("staging", "индекс")
        } else {
            lang.tr("changelists", "списки")
        };
        let prefix = if width <= 64 {
            ""
        } else {
            lang.tr("mode: ", "режим: ")
        };
        let separator = if ascii { "|" } else { "·" };
        let mut full = format!("{base} {separator} {prefix}{mode}");
        let mut short = format!("{base} {separator} {mode}");
        if let Some(target) = &s.merge_target {
            let target = clean_text(target.strip_prefix("refs/heads/").unwrap_or(target));
            full += &format!(" · {} {target}", lang.tr("into", "в"));
            short += &format!(" {} {target}", if ascii { "->" } else { "→" });
            if let Some((a, b)) = s.target_counts {
                full += &format!(
                    ": {a} {}, {b} {}",
                    lang.tr("ahead", "впереди"),
                    lang.tr("behind", "позади")
                );
                short += &if ascii {
                    format!(" +{a} -{b}")
                } else {
                    format!(" ↑{a} ↓{b}")
                };
            }
        }
        if let Some(r) = &s.remote {
            let remote = r
                .tracking_ref
                .strip_prefix("refs/remotes/")
                .unwrap_or(&r.tracking_ref)
                .split('/')
                .next()
                .unwrap_or("origin");
            full += &format!(
                " · {}: {} {}, {} {}",
                clean_text(remote),
                r.ahead,
                lang.tr("to push", "к отправке"),
                r.behind,
                lang.tr("to pull", "к получению")
            );
            short += &if ascii {
                format!(
                    " {} +{} -{}",
                    lang.tr("remote", "сервер"),
                    r.ahead,
                    r.behind
                )
            } else {
                format!(" ☁ ↑{} ↓{}", r.ahead, r.behind)
            };
        }
        if Line::raw(&full).width() <= width as usize {
            full
        } else {
            short
        }
    }
}

impl CommitScreenState {
    pub(super) fn progress_label(&self, l: UiLang) -> &'static str {
        if self.can_abort() {
            l.tr("Continue rebase", "Продолжить перебазирование")
        } else {
            l.tr("Recover rebase", "Восстановить перебазирование")
        }
    }
    pub(super) fn abort_label(&self, l: UiLang) -> &'static str {
        if self.interactive().is_some() {
            return l.tr("Abort rebase", "Прервать перебазирование");
        }
        use vibe_wt::git_client::ConflictOpKind::*;
        match self
            .snapshot
            .as_ref()
            .and_then(|s| s.repo.conflicts.in_progress)
        {
            Some(Merge) => l.tr("Abort merge", "Прервать слияние"),
            Some(Rebase) => l.tr("Abort rebase", "Прервать перебазирование"),
            Some(CherryPick) => l.tr("Abort cherry-pick", "Прервать перенос коммита"),
            Some(Revert) => l.tr("Abort revert", "Прервать обратный коммит"),
            None => l.tr("No operation in progress", "Нет активной операции"),
        }
    }
    pub(super) fn conflict_banner(&self, l: UiLang, ascii: bool) -> Option<String> {
        use vibe_wt::git_client::ConflictOpKind::*;
        let c = &self.snapshot.as_ref()?.repo.conflicts;
        if c.in_progress.is_none() && c.entries.is_empty() {
            let repo = &self.snapshot.as_ref()?.repo;
            return (repo.branch.is_none() && repo.head_oid.is_some())
                .then(|| l.tr("Detached HEAD", "Отсоединённый HEAD").into());
        }
        let name = match c.in_progress {
            Some(Merge) => l.tr("Merge in progress", "Слияние"),
            Some(Rebase) => l.tr("Rebase in progress", "Перебазирование"),
            Some(CherryPick) => l.tr("Cherry-pick in progress", "Перенос коммита"),
            Some(Revert) => l.tr("Revert in progress", "Обратный коммит"),
            None => l.tr("Unmerged files", "Неслитые файлы"),
        };
        if let Some(Overlay::ConflictResolver(modal)) = &self.overlay {
            let arrow = if ascii { "<-" } else { "←" };
            return Some(format!(
                "{name} · {} {arrow} {}",
                clean_text(&modal.ours_label),
                clean_text(&modal.theirs_label)
            ));
        }
        let n = c.entries.len();
        let noun = if l == UiLang::En {
            if n == 1 { "conflict" } else { "conflicts" }
        } else if n % 10 == 1 && n % 100 != 11 {
            "конфликт"
        } else if (2..=4).contains(&(n % 10)) && !(12..=14).contains(&(n % 100)) {
            "конфликта"
        } else {
            "конфликтов"
        };
        Some(format!(
            "{name} · {n} {noun} · {}",
            l.tr(
                "Enter: resolve · F2: continue / abort",
                "Enter: разрешить · F2: продолжить / прервать"
            )
        ))
    }
}

impl CommitScreenState {
    pub(super) fn line_selected(&self, path: &str, hunk: usize, line: usize) -> bool {
        if !self.selection.is_selected(path)
            && let Some(s) = &self.snapshot
            && let Some(e) = s.files.get(path).and_then(|edits| edits.get(hunk))
        {
            return s.lists.selection.included.iter().any(|m| {
                m.anchor == e.key.anchor
                    && (m.lines.is_empty() || m.lines.iter().any(|(i, _)| *i == line as u64))
            });
        }
        self.selection
            .hunk_selections()
            .get(path)
            .filter(|s| !s.is_empty())
            .map_or_else(
                || self.selection.is_selected(path),
                |ss| {
                    ss.iter().any(|s| {
                        s.hunk_index == hunk
                            && s.lines.as_ref().is_none_or(|rs| {
                                rs.iter().any(|r| r.start <= line && line <= r.end)
                            })
                    })
                },
            )
    }
}
