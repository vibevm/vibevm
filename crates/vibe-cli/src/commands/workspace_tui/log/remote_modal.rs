specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use crate::commands::tree::tui::ui::Window;
use ratatui_core::text::Line;
use vibe_wt::git_client::{PushPreview, PushRemoteOptions};

pub(super) fn redact_remote_url(raw: &str) -> String {
    let url = raw.split(['?', '#']).next().unwrap_or_default();
    let (scheme, rest) = url
        .split_once("://")
        .map_or(("", url), |(s, r)| (&url[..s.len() + 3], r));
    let end = rest.find('/').unwrap_or(rest.len());
    let host = rest[..end].rsplit('@').next().unwrap_or_default();
    format!("{scheme}{host}{}", &rest[end..]).replace(char::is_control, " ")
}

fn redact(text: &str) -> String {
    let mut quote = None;
    text.split_inclusive(|c: char| {
        if quote == Some(c) {
            quote = None;
        } else if quote.is_none() && matches!(c, '\'' | '"') {
            quote = Some(c);
        }
        c == '\n' || quote.is_none() && c.is_whitespace()
    })
    .map(|part| {
        let token = part.trim_end();
        let space = &part[token.len()..];
        let clean = token.split(['?', '#']).next().unwrap_or_default();
        let word = if clean.contains(['/', '\\', '@']) || clean.contains(".git") {
            "[remote]"
        } else {
            clean
        };
        format!("{word}{space}")
    })
    .collect::<String>()
    .replace(|c: char| c.is_control() && c != '\n', " ")
}

pub(super) fn format_remote_error(
    op: &str,
    remote: &str,
    err: &vibe_wt::WtError,
) -> (String, String, String) {
    let raw = match err {
        vibe_wt::WtError::Git { stderr, .. } => stderr.clone(),
        _ => err.to_string(),
    };
    let msg = raw.to_ascii_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| msg.contains(w));
    let (en, ru) = if msg.contains("result uncertain") {
        (
            "Push result uncertain, reconcile with vwt fetch before retrying",
            "Результат отправки неизвестен, выполните vwt fetch перед повтором",
        )
    } else if msg.contains("remote-cancelled") {
        ("Remote operation cancelled", "Сетевая операция отменена")
    } else if msg.contains("reviewed branch") {
        (
            "Branch or commit changed; review again",
            "Ветка или коммит изменились, проверьте снова",
        )
    } else if msg.contains("offline") {
        ("vwt is running with --offline", "vwt запущен с --offline")
    } else if has(&["stale info", "stale lease", "lease mismatch"]) {
        (
            "remote changed since preview — Fetch and review again",
            "сервер изменился после просмотра — получите данные и проверьте снова",
        )
    } else if has(&[
        "authentication",
        "permission denied",
        "could not read username",
        "could not read password",
        "terminal prompts disabled",
        "publickey",
    ]) {
        (
            "authentication failed — configure ssh-agent or credential helper",
            "ошибка авторизации — настройте ssh-agent или credential helper",
        )
    } else if has(&[
        "repository not found",
        "does not appear to be a git repository",
    ]) || msg.contains("repository") && msg.contains("not found")
    {
        ("repository not found", "репозиторий не найден")
    } else if has(&[
        "unreachable",
        "timed out",
        "timeout",
        "could not resolve",
        "failed to connect",
        "connection refused",
        "no route to host",
    ]) {
        (
            "server unreachable or timed out",
            "сервер недоступен или истекло время ожидания",
        )
    } else if has(&["non-fast-forward", "fetch first", "[rejected]"]) {
        (
            "remote has new commits — Pull first, then push",
            "на сервере новые коммиты — сначала Pull, затем Push",
        )
    } else {
        (
            "check remote and repository state",
            "проверьте репозиторий и подключение",
        )
    };
    let prep = if op == "Push" { "to" } else { "from" };
    let name = redact(remote);
    (
        format!("{op} {prep} {name} failed: {en} · F2: actions · v: details"),
        format!("{op} ({name}): {ru} · F2: действия · v: детали"),
        redact(&raw),
    )
}

pub(super) struct PushModalState {
    pub preview: PushPreview,
    remote_ahead_commits: Vec<(String, String)>,
    pub allow_force: bool,
    pub confirm: bool,
    pub scroll: usize,
}
impl PushModalState {
    pub fn new(preview: PushPreview) -> Self {
        Self::with_remote_ahead(preview, vec![])
    }
    pub fn with_remote_ahead(
        preview: PushPreview,
        remote_ahead_commits: Vec<(String, String)>,
    ) -> Self {
        let confirm =
            !preview.needs_force_with_lease && (preview.ahead > 0 || preview.needs_upstream);
        Self {
            remote_ahead_commits,
            preview,
            allow_force: false,
            confirm,
            scroll: 0,
        }
    }
    fn enabled(&self) -> bool {
        let p = &self.preview;
        if p.needs_force_with_lease {
            self.allow_force && p.expected_remote_oid.is_some()
        } else {
            p.ahead > 0 || p.needs_upstream
        }
    }
    pub fn build_push_options(&self) -> Option<PushRemoteOptions> {
        let p = &self.preview;
        (self.confirm && self.enabled()).then(|| PushRemoteOptions {
            remote: Some(p.remote.clone()),
            force_with_lease: p.needs_force_with_lease,
            expected_remote_oid: p.expected_remote_oid.clone(),
            expected_branch: Some(p.branch.clone()),
            expected_local_oid: Some(p.local_oid.clone()),
            set_upstream: p.needs_upstream,
            offline: false,
            dry_run: false,
            exec: Default::default(),
        })
    }
    pub fn key(&mut self, k: KeyEvent) {
        match (k.code, k.modifiers) {
            (K::Char(' '), M::NONE) if self.preview.needs_force_with_lease => {
                self.allow_force = !self.allow_force;
                self.confirm = false;
            }
            (K::Tab | K::BackTab, M::NONE | M::SHIFT) => {
                self.confirm = !self.confirm && self.enabled()
            }
            (K::Left, M::NONE) => self.confirm = false,
            (K::Right, M::NONE) => self.confirm = self.enabled(),
            (code, M::NONE) => {
                self.scroll =
                    input::moved(self.scroll, code, 5, self.preview.outgoing_commits.len())
            }
            _ => {}
        }
    }
    pub fn bar(&self, l: UiLang) -> &'static str {
        if self.preview.needs_force_with_lease {
            l.tr("Space: toggle · Left/Right: choose · Enter: confirm · Esc: cancel · PgUp/PgDn: scroll", "Пробел: флажок · Влево/вправо: выбор · Enter: подтвердить · Esc: отмена · PgUp/PgDn: прокрутка")
        } else {
            l.tr(
                "Left/Right: choose · Enter: confirm · Esc: cancel · PgUp/PgDn: scroll",
                "Влево/вправо: выбор · Enter: подтвердить · Esc: отмена · PgUp/PgDn: прокрутка",
            )
        }
    }
    pub fn draw(&self, area: Rect, b: &mut Buffer, t: &Theme, l: UiLang) {
        let p = &self.preview;
        let force = p.needs_force_with_lease;
        let dest = format!("{}/{}", p.remote, p.branch).replace(char::is_control, " ");
        let title = if force {
            let warn = if t.tier().uses_ascii_frames() {
                "!"
            } else {
                "⚠"
            };
            format!(
                "{warn} {}",
                l.tr(
                    "DANGER ZONE · Force push with lease",
                    "ОПАСНАЯ ЗОНА · Принудительная отправка",
                )
            )
        } else {
            format!("{} · {dest}", l.tr("Push", "Отправка"))
        };
        let w = area.width.min(108);
        let h = area.height.min(23);
        let inner = Window::centered_with(
            area,
            b,
            Line::styled(
                format!(" {} ", render::caption(&title, t)),
                if force { t.danger_badge() } else { t.title() },
            ),
            w,
            h,
            if force { t.danger_border() } else { t.border() },
            t,
        );
        if inner.is_empty() {
            return;
        }
        let mut y = 0;
        let mut row = |text: &str, style| {
            line(
                inner,
                y,
                b,
                style,
                &ellipsize(&render::caption(text, t), inner.width, t),
            );
            y += 1;
        };
        row(
            &format!(
                "{}: {dest} ({})",
                l.tr("To", "Куда"),
                redact_remote_url(&p.remote_url)
            ),
            t.text(),
        );
        if force {
            let n = p.behind;
            let remote = &p.remote;
            let count = history_ops::count(n, l);
            let mut lost = match l {
                UiLang::En => format!("{count} on {remote} will be lost"),
                UiLang::Ru => format!("Будет потеряно на {remote}: {count}"),
            };
            if let Some((id, msg)) = self.remote_ahead_commits.first() {
                lost.push(':');
                if n == 1 {
                    lost.push_str(&format!(" {} {msg}", short(id)));
                }
            }
            row(&lost, t.danger());
            if n > 1 {
                for (id, msg) in self.remote_ahead_commits.iter().take(4) {
                    row(&format!("  {} {msg}", short(id)), t.text());
                }
                if n > 4 {
                    row(&format!("... +{} {}", n - 4, l.tr("more", "ещё")), t.dim());
                }
            }
            if p.expected_remote_oid.is_none() {
                row(
                    l.tr(
                        "Lease unavailable — force push disabled",
                        "Нет ожидаемого коммита — отправка запрещена",
                    ),
                    t.danger(),
                );
            }
        }
        if p.needs_upstream {
            row(
                l.tr("Will set upstream", "Будет настроено отслеживание ветки"),
                t.text(),
            );
        }
        if p.ahead == 0 && !force && !p.needs_upstream {
            row(
                l.tr("Nothing to push — up to date", "Нет изменений для отправки"),
                t.dim(),
            );
        } else {
            let count = history_ops::count(p.ahead, l);
            let outgoing = match l {
                UiLang::En => count.replacen(' ', " outgoing ", 1),
                UiLang::Ru => format!("{count} для отправки"),
            };
            row(&format!("{outgoing}:"), t.accent());
        }
        let last = inner.height - 1;
        let limit = last.saturating_sub(if force { 2 } else { 0 });
        for (i, c) in p
            .outgoing_commits
            .iter()
            .skip(self.scroll)
            .take(limit.saturating_sub(y) as usize)
            .enumerate()
        {
            let text = format!("  {} {}", c.short_oid, c.subject);
            line(
                inner,
                y + i as u16,
                b,
                t.text(),
                &ellipsize(&text, inner.width, t),
            );
        }
        if force && last >= 2 {
            let mark = if self.allow_force { "x" } else { " " };
            line(
                inner,
                last - 2,
                b,
                t.text(),
                &format!(
                    "[{mark}] {}",
                    l.tr(
                        "I understand this rewrites remote history",
                        "Я понимаю, что удалённая история будет переписана"
                    )
                ),
            );
            if !self.allow_force && p.expected_remote_oid.is_some() {
                line(
                    inner,
                    last - 1,
                    b,
                    t.dim(),
                    l.tr(
                        "Check the box to enable force push",
                        "Для отправки установите флажок",
                    ),
                );
            }
        }
        let button = |focus, label: &str| {
            format!(
                "{}{label}",
                if focus && t.tier() == crate::commands::tree::tui::theme::Tier::T0 {
                    "> "
                } else {
                    ""
                }
            )
        };
        let cancel = button(!self.confirm, l.tr("[ Cancel ]", "[ Отмена ]"));
        let action = button(
            self.confirm,
            if force {
                l.tr("[ Force push ]", "[ Отправить с заменой ]")
            } else {
                l.tr("[ Push ]", "[ Отправить ]")
            },
        );
        let (left, right) = render::split(inner, Line::raw(&cancel).width() as u16 + 2);
        let style = if self.confirm {
            t.text()
        } else {
            t.selection()
        };
        line(left, last, b, style, &cancel);
        line(
            right,
            last,
            b,
            if !self.enabled() {
                t.dim()
            } else if self.confirm {
                t.selection()
            } else if force {
                t.danger()
            } else {
                t.text()
            },
            &action,
        );
    }
}
