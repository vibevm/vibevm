specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use ratatui_core::widgets::Widget;
use ratatui_widgets::clear::Clear;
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

pub(super) struct PushModalState {
    pub preview: PushPreview,
    pub allow_force: bool,
    pub confirm: bool,
    pub scroll: usize,
}
impl PushModalState {
    pub fn new(preview: PushPreview) -> Self {
        Self {
            preview,
            allow_force: false,
            confirm: false,
            scroll: 0,
        }
    }
    fn enabled(&self) -> bool {
        let p = &self.preview;
        if p.needs_force_with_lease {
            self.allow_force && p.expected_remote_oid.is_some()
        } else {
            !p.outgoing_commits.is_empty() || p.needs_upstream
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
            l.tr(
                "DANGER ZONE · Force push with lease",
                "ОПАСНАЯ ЗОНА · Принудительная отправка",
            )
            .into()
        } else {
            format!("{} · {dest}", l.tr("Push", "Отправка"))
        };
        let w = area.width.min(108);
        let h = area.height.min(23);
        let r = Rect::new(
            area.x + (area.width - w) / 2,
            area.y + (area.height - h) / 2,
            w,
            h,
        );
        if r.is_empty() {
            return;
        }
        Clear.render(r, b);
        let inner = frame(r, b, t, &render::caption(&title, t));
        if inner.is_empty() {
            return;
        }
        if force {
            for y in [r.y, r.bottom() - 1] {
                b.set_style(Rect::new(r.x, y, w, 1), t.danger());
            }
            for x in [r.x, r.right() - 1] {
                b.set_style(Rect::new(x, r.y, 1, h), t.danger());
            }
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
            let en_behind = if p.behind == 1 { "commit" } else { "commits" };
            let ru_behind = match (p.behind % 100, p.behind % 10) {
                (11..=14, _) => "коммитов",
                (_, 1) => "коммит",
                (_, 2..=4) => "коммита",
                _ => "коммитов",
            };
            row(
                &l.tr(
                    &format!(
                        "Remote {dest} is ahead by {} {en_behind} — force push will rewrite remote history",
                        p.behind
                    ),
                    &format!(
                        "Ветка {dest} впереди на {} {ru_behind} — отправка перепишет удалённую историю",
                        p.behind
                    ),
                )
                .to_owned(),
                t.danger(),
            );
            if let Some(oid) = &p.expected_remote_oid {
                row(
                    &format!(
                        "{}: {}",
                        l.tr("Expected remote commit", "Ожидаемый удалённый коммит"),
                        short(oid)
                    ),
                    t.text(),
                );
            } else {
                row(
                    l.tr(
                        "Expected remote commit unavailable — force push disabled",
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
            let en_out = if p.ahead == 1 {
                "outgoing commit"
            } else {
                "outgoing commits"
            };
            let ru_out = match (p.ahead % 100, p.ahead % 10) {
                (11..=14, _) => "коммитов для отправки",
                (_, 1) => "коммит для отправки",
                (_, 2..=4) => "коммита для отправки",
                _ => "коммитов для отправки",
            };
            row(
                &format!("{} {}:", p.ahead, l.tr(en_out, ru_out)),
                t.accent(),
            );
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
        let cancel = if self.confirm {
            l.tr("[ Cancel ]", "[ Отмена ]")
        } else {
            l.tr("> [ Cancel ]", "> [ Отмена ]")
        };
        let action = match (force, self.confirm) {
            (true, true) => l.tr("> [ Force push ]", "> [ Отправить с заменой ]"),
            (true, false) => l.tr("[ Force push ]", "[ Отправить с заменой ]"),
            (false, true) => l.tr("> [ Push ]", "> [ Отправить ]"),
            (false, false) => l.tr("[ Push ]", "[ Отправить ]"),
        };
        let (left, right) = render::split(inner, if self.confirm { 12 } else { 14 });
        line(
            left,
            last,
            b,
            if self.confirm {
                t.text()
            } else {
                t.selection()
            },
            cancel,
        );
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
            action,
        );
    }
}
