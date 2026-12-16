//! Reviewed push destination, controls and remote worker dispatch.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use ratatui_core::{buffer::Buffer, layout::Rect, text::Span, widgets::Widget};
use ratatui_crossterm::crossterm::event::KeyCode as K;
use ratatui_widgets::{
    block::Block,
    clear::Clear,
    paragraph::{Paragraph, Wrap},
};
use vibe_wt::git_client::{
    FetchOptions, PullOptions, PushPreview, PushRemoteOptions, fetch_remote, preview_push,
    pull_remote, push_remote,
};

pub(super) fn run_remote_command(root: &Path, command: Command) -> vibe_wt::WtResult<Reply> {
    match command {
        Command::InspectPush => preview_push(root, &Default::default()).map(Reply::PushPreview),
        Command::RunPush(mut opts, cancel) => {
            opts.exec.cancel = Some(cancel);
            let r = push_remote(root, &opts)?;
            Ok(Reply::RemoteDone(format!(
                "Pushed {}/{}",
                r.remote, r.branch
            )))
        }
        Command::RunFetch(cancel) => {
            let mut opts = FetchOptions::default();
            opts.exec.cancel = Some(cancel);
            let r = fetch_remote(root, &opts)?;
            Ok(Reply::RemoteDone(format!("Fetched {}", r.remote)))
        }
        Command::RunPull(mode, cancel) => {
            let mut opts = PullOptions {
                mode,
                ..Default::default()
            };
            opts.exec.cancel = Some(cancel);
            let r = pull_remote(root, &opts)?;
            Ok(if r.halted_conflict {
                Reply::PullConflict(format!(
                    "Pull stopped: {} conflicts",
                    r.conflict_paths.len()
                ))
            } else {
                Reply::RemoteDone(format!("Pulled {}/{}", r.remote, r.branch))
            })
        }
        _ => unreachable!(),
    }
}

pub(super) fn redact_remote_url(url: &str) -> String {
    let clean = clean_text(url);
    let url = clean.split(['?', '#']).next().unwrap_or_default();
    let (scheme, rest) = url.split_at(url.find("://").map_or(0, |i| i + 3));
    format!("{scheme}{}", rest.rsplit('@').next().unwrap_or_default())
}

pub(super) struct CommitPushModal {
    pub(super) preview: PushPreview,
    confirm: bool,
    allow_force: bool,
    scroll: u16,
}
impl CommitPushModal {
    pub(super) fn new(preview: PushPreview) -> Self {
        Self {
            preview,
            confirm: false,
            allow_force: false,
            scroll: 0,
        }
    }
    fn disabled(&self) -> Option<&'static str> {
        let p = &self.preview;
        if p.needs_force_with_lease && p.expected_remote_oid.is_none() {
            Some("Missing expected remote OID")
        } else if p.needs_force_with_lease && !self.allow_force {
            Some("Check the box to enable force push")
        } else if p.outgoing_commits.is_empty() && !p.needs_upstream {
            Some("Nothing to push")
        } else {
            None
        }
    }
    fn build_push_options(&self) -> Option<PushRemoteOptions> {
        let p = &self.preview;
        self.disabled().is_none().then(|| PushRemoteOptions {
            remote: Some(p.remote.clone()),
            force_with_lease: p.needs_force_with_lease,
            expected_remote_oid: p.expected_remote_oid.clone(),
            expected_branch: Some(p.branch.clone()),
            expected_local_oid: Some(p.local_oid.clone()),
            set_upstream: p.needs_upstream,
            ..Default::default()
        })
    }
    pub(super) fn draw(&self, area: Rect, buf: &mut Buffer, theme: &Theme) {
        let p = &self.preview;
        let force = p.needs_force_with_lease;
        let dest = clean_text(&format!("{}/{}", p.remote, p.branch));
        let title = if force {
            "DANGER ZONE · Force push with lease".into()
        } else {
            format!("Push · {dest}")
        };
        let mut text = format!(
            "Destination: {dest}\n{}\n",
            redact_remote_url(&p.remote_url)
        );
        if force {
            let oid = p.expected_remote_oid.as_deref().unwrap_or("unknown");
            let noun = if p.behind == 1 { "commit" } else { "commits" };
            text.push_str(&format!(
                "Remote {dest} is ahead by {} {noun} — force push will rewrite remote history\nExpected remote commit: {oid}\n",
                p.behind
            ));
        }
        for c in &p.outgoing_commits {
            text.push_str(&format!("{} {}\n", c.short_oid, clean_text(&c.subject)));
        }
        let mut modal = modal_rect(area, &text);
        if force {
            modal.height = (modal.height + 2).min(area.height);
            modal.y = area.y + (area.height - modal.height) / 2;
        }
        Clear.render(modal, buf);
        let block = Block::bordered()
            .style(theme.panel())
            .title(title)
            .border_style(if force {
                theme.danger()
            } else {
                theme.accent()
            });
        let mut body = block.inner(modal);
        block.render(modal, buf);
        let mut footer = body;
        footer.height = body.height.min(if force { 3 } else { 2 });
        body.height -= footer.height;
        footer.y += body.height;
        Paragraph::new(text)
            .wrap(Wrap { trim: false })
            .scroll((self.scroll, 0))
            .render(body, buf);
        let mut lines = vec![];
        if force {
            let mark = if self.allow_force { "x" } else { " " };
            lines.push(Line::raw(format!(
                "[{mark}] I understand this rewrites remote history"
            )));
        }
        lines.push(Line::styled(
            self.disabled().unwrap_or_default(),
            theme.dim(),
        ));
        let cancel = if self.confirm {
            theme.text()
        } else {
            theme.row_selection()
        };
        let push = if self.disabled().is_some() {
            theme.dim()
        } else if self.confirm {
            theme.row_selection()
        } else if force {
            theme.danger()
        } else {
            theme.text()
        };
        lines.push(Line::from(vec![
            Span::styled(
                if self.confirm {
                    "[ Cancel ]"
                } else {
                    "> [ Cancel ]"
                },
                cancel,
            ),
            Span::raw("  "),
            Span::styled(
                match (force, self.confirm) {
                    (true, true) => "> [ Force push ]",
                    (true, false) => "[ Force push ]",
                    (false, true) => "> [ Push ]",
                    (false, false) => "[ Push ]",
                },
                push,
            ),
        ]));
        Paragraph::new(lines).render(footer, buf);
    }
}
impl CommitScreenState {
    pub(super) fn reset_remote(&mut self) {
        self.remote_cancel.store(true, Ordering::Release);
        self.remote_cancel = Arc::default();
        self.remote_active = false;
        self.inspecting_push = false;
        self.push_after_commit = false;
        self.busy = false;
    }
    pub(super) fn refresh_remote(&mut self) {
        if let Some(root) = self.root.clone() {
            self.activate(root);
        }
    }
    pub(super) fn start_remote(&mut self, make: impl FnOnce(Arc<AtomicBool>) -> Command) {
        self.remote_cancel = Arc::new(AtomicBool::new(false));
        let command = make(self.remote_cancel.clone());
        self.inspecting_push = matches!(command, Command::InspectPush);
        self.remote_active = !self.inspecting_push;
        self.busy = true;
        self.enqueue(command);
    }
    pub(super) fn request_push_preview(&mut self, selector: bool, lang: UiLang) {
        if !self.refuse_mutation(selector, lang) {
            self.start_remote(|_| Command::InspectPush);
        }
    }
    pub(super) fn push_key(
        &mut self,
        mut modal: CommitPushModal,
        code: K,
        selector: bool,
        lang: UiLang,
    ) {
        match code {
            K::Esc => return self.refresh_remote(),
            K::Enter if !modal.confirm => return self.refresh_remote(),
            K::Right | K::Tab => modal.confirm = true,
            K::Left | K::BackTab => modal.confirm = false,
            K::Up => modal.scroll = modal.scroll.saturating_sub(1),
            K::Down if usize::from(modal.scroll) < modal.preview.outgoing_commits.len() => {
                modal.scroll += 1
            }
            K::Char(' ') if modal.preview.needs_force_with_lease => modal.allow_force ^= true,
            K::Enter if !self.refuse_mutation(selector, lang) => {
                if let Some(opts) = modal.build_push_options() {
                    return self.start_remote(|c| Command::RunPush(opts, c));
                }
            }
            _ => {}
        }
        self.overlay = Some(Overlay::PushPreview(modal));
    }
}

pub(super) fn button_lines(
    s: &CommitScreenState,
    width: u16,
    theme: &Theme,
    l: UiLang,
    key: &str,
) -> Vec<Line<'static>> {
    let mark = if s.amend_enabled() { "x" } else { " " };
    let amend = l.tr("Amend", "Дополнить последний");
    let action = if s.amend_enabled() {
        l.tr("Amend", "Дополнить")
    } else {
        l.tr("Commit", "Коммит")
    };
    let mut lines = vec![Line::raw(format!("[{mark}] {amend} (Alt+M)"))];
    let style = |i| {
        if s.focus == CommitFocus::Buttons && s.commit_button == i {
            theme.row_selection()
        } else {
            theme.accent()
        }
    };
    let first = Span::styled(format!("[ {action} ({key}) ]"), style(0));
    let mut second = format!("[ {} ]", l.tr("Commit and Push", "Коммит и Push"));
    let size = first.width() + 2 + Line::raw(&second).width();
    if s.ctrl_shift_k && size + " (Ctrl+Shift+K)".len() <= width as usize {
        second.push_str(" (Ctrl+Shift+K)");
    }
    let second = Span::styled(second, style(1));
    if size <= width as usize {
        lines.push(Line::from(vec![first, Span::raw("  "), second]));
    } else {
        lines.push(Line::from(first));
        lines.push(Line::from(second));
    }
    let reason = s
        .notice
        .as_deref()
        .or_else(|| s.disabled_reason(l))
        .unwrap_or_default();
    lines.push(Line::raw(clean_text(&s.status_notice(reason, l))));
    lines
}
