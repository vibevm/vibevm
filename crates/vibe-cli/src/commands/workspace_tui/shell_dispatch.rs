//! Active screen rendering, event dispatch, and input capture.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::{AppEvent, Screen, WorkspaceApp};
use crate::commands::tree::tui;
use anyhow::Result;
use rat_salsa::Control;
use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::Event;

pub(super) fn draw_active_screen(
    area: Rect,
    content: Rect,
    buf: &mut Buffer,
    app: &mut WorkspaceApp,
) {
    let theme = app.tree.as_ref().map_or(&app.theme, |tree| &tree.theme);
    match app.active {
        Screen::Commit => {
            app.commit
                .draw(content, buf, theme, app.lang, app.commit_submit_key_label())
        }
        Screen::Projects | Screen::Bookmarks | Screen::Log => {
            super::header_coords::draw_stub_screen(content, buf, theme, app.lang, app.active)
        }
        Screen::Branches => {
            app.branches.draw(content, buf, theme, app.lang);
            app.branches.draw_overlay(
                area,
                buf,
                theme,
                app.lang,
                app.chrome_height(),
                app.is_selector(),
            );
        }
        Screen::Worktrees => app.draw_worktrees(content, buf),
        Screen::Files => app.files.draw(
            content,
            buf,
            theme,
            &app.color_policy,
            &mut app.dir_cache,
            app.lang,
        ),
        Screen::Tree => {
            if let Some(tree) = &mut app.tree {
                tui::render::draw_with_hits(content, buf, tree, &mut app.mouse.hits)
            }
        }
        Screen::Network => {
            app.tg
                .draw_with_hits(content, buf, theme, app.lang, &mut app.mouse.hits)
        }
        Screen::Repos => {
            app.repos.update_local_hint(theme);
            app.repos
                .draw_with_hits(content, buf, theme, app.lang, &mut app.mouse.hits);
            if app.repos.draw_editor_overlay(area, buf, theme, app.lang) {
                app.mouse.hits.block(area);
            }
        }
        Screen::Contribute => {
            app.contrib
                .draw_with_hits(content, buf, theme, app.lang, &mut app.mouse.hits)
        }
        Screen::Settings => {
            if let Some(settings) = &mut app.settings {
                super::super::prefs::tui::render::draw_with_hits(
                    content,
                    buf,
                    settings,
                    &mut app.mouse.hits,
                )
            }
        }
    }
}

pub(super) fn handle_active_screen_event(
    event: &Event,
    app: &mut WorkspaceApp,
) -> Result<Control<AppEvent>> {
    if app.active == Screen::Commit {
        let selector = app.is_selector();
        match app.commit.handle(event, selector, app.lang) {
            super::commit::CommitAction::Handled => {}
            super::commit::CommitAction::OpenInFiles(path) => {
                let left = path.parent().unwrap_or(&path).to_owned();
                app.navigate(Screen::Files, super::NavIntent::OpenFiles { left, right: None });
            }
            super::commit::CommitAction::RequestVwtUndo => app.worktree_notice(app.lang.tr("Use vwt undo in this worktree to review and undo the last operation", "Для просмотра и отмены последней операции выполните vwt undo в этом рабочем дереве")),
        }
        return Ok(Control::Changed);
    }
    if let Event::Key(key) = event {
        if app.active == Screen::Worktrees {
            return Ok(app.worktree_key(*key));
        }
        if app.active == Screen::Branches {
            return Ok(app.branches_key(*key));
        }
        if app.active == Screen::Files {
            return Ok(app.file_input(event));
        }
        if app.active == Screen::Contribute {
            return app.contrib_key(*key);
        }
        if app.active == Screen::Settings {
            return super::settings_screen::handle(event, app);
        }
        if app.active == Screen::Network {
            use super::tg::Outcome;
            match app.tg.handle(*key, app.lang) {
                Outcome::None => {}
                Outcome::Quit => {
                    app.quit = true;
                    return Ok(Control::Quit);
                }
                Outcome::Jump(repo) => app.jump_to_repo(&repo),
                Outcome::CreateSpot(alias) => {
                    app.navigate(Screen::Repos, super::NavIntent::Plain);
                    app.repos.create_for_account(&alias, app.lang);
                }
                Outcome::RepoToggle(repo, enabled) => {
                    if let Some(a) = app.repos.network_action(&repo, Some(enabled)) {
                        return Ok(app.submit(super::PendingAction::Repo(a)));
                    }
                    app.unavailable();
                }
                Outcome::RepoInfo(repo) => {
                    if let Some(a) = app.repos.network_action(&repo, None) {
                        return Ok(app.submit(super::PendingAction::Repo(a)));
                    }
                    app.unavailable();
                }
                Outcome::Action(a) => {
                    return Ok(app.submit(super::PendingAction::Tg(a)));
                }
            }
            return Ok(Control::Changed);
        }
        if app.active == Screen::Repos {
            if let Some((screen, intent)) = app.repos.local_jump(*key) {
                app.navigate(screen, intent);
                return Ok(Control::Changed);
            }
            let quit = app.repos.handle(*key, app.lang);
            if let Some(plan) = app.repos.take_copy_plan() {
                if let Some(layout) = &app.layout {
                    return Ok(app.submit(super::PendingAction::Copy(
                        layout.settings_dir().into(),
                        Box::new(plan),
                    )));
                }
                app.unavailable();
                return Ok(Control::Changed);
            }
            if let Some(batch) = app.repos.take_profile_batch() {
                return Ok(app.submit(super::PendingAction::ProfileBatch(batch)));
            }
            if let Some(action) = app.repos.take_action() {
                return Ok(app.submit(super::PendingAction::Repo(action)));
            }
            if quit {
                app.quit = true;
                return Ok(Control::Quit);
            }
            return Ok(Control::Changed);
        }
    }
    if app.active == Screen::Tree
        && let Some(tree) = &mut app.tree
    {
        return Ok(match tui::input::handle(event, tree)? {
            Control::Quit => {
                app.quit = true;
                Control::Quit
            }
            Control::Changed => Control::Changed,
            Control::Unchanged => Control::Unchanged,
            Control::Event(tui::AppEvent::Event(event)) => {
                Control::Event(AppEvent::Terminal(event))
            }
            _ => Control::Continue,
        });
    }
    Ok(Control::Continue)
}

pub(super) fn captures(app: &WorkspaceApp) -> bool {
    match app.active {
        Screen::Commit => app.commit.captures(),
        Screen::Projects | Screen::Bookmarks | Screen::Log => false,
        Screen::Worktrees => app.embedded_focused() && app.embedded_files.captures(),
        Screen::Branches => app.branches.captures(),
        Screen::Files => app.files.captures(),
        Screen::Contribute => app.contrib.captures_keys(),
        Screen::Network => app.tg.captures_keys(),
        Screen::Repos => app.repos.captures_keys(),
        Screen::Settings => app
            .settings
            .as_ref()
            .is_some_and(|settings| settings.captures_keys()),
        Screen::Tree => app.tree.as_ref().is_some_and(|tree| {
            tree.modal_open
                || tree.search.is_some()
                || tree.menu.is_some()
                || tree.copy_settings.is_some()
                || tree.file_dest.is_some()
                || tree.confirm_quit
        }),
    }
}

// Bounded background dispatch for the Commit slot.
pub(super) mod commit_jobs {
    use super::super::commit::{Reply, Snapshot};
    use std::{collections::BTreeSet, path::Path};
    use vibe_wt::{RepoContext, WtResult, family::FamilyStore, git_client::*, shelf::ShelfStore};

    pub(crate) enum Mutation {
        Create(String),
        Rename(String, String),
        Delete(String),
        Active(String),
        Move(String, String),
        Continue,
        Abort,
        AddIgnore { path: String, local_exclude: bool },
    }
    pub(crate) enum Command {
        LoadSnapshot,
        LoadDiff {
            rel_path: String,
            reveal_secrets: bool,
        },
        RunCommit {
            selection: SelectionSet,
            all_paths: Vec<String>,
            message: String,
        },
        Mutate {
            place: String,
            operation: Mutation,
        },
    }
    pub(crate) fn load(root: &Path) -> WtResult<Snapshot> {
        vibe_wt::git::audit::without_preview_writes(|| {
            let context = RepoContext::discover(root)?;
            let repo = inspect_repo_snapshot(root)?;
            let family = FamilyStore::new(&context.git_common_dir).read()?;
            let place = family
                .places
                .values()
                .find(|p| Path::new(&p.path) == repo.worktree_root);
            let place_id = place.map_or_else(
                || {
                    if context.git_common_dir.parent() == Some(repo.worktree_root.as_path()) {
                        "wt0".into()
                    } else {
                        repo.worktree_root.to_string_lossy().into_owned()
                    }
                },
                |p| p.id.clone(),
            );
            let place_label = place.map_or_else(|| "wt0".into(), |p| p.label.clone());
            let mut lists = ChangelistStore::new(&context.git_common_dir).read_place(&place_id)?;
            let live: BTreeSet<_> = repo
                .changes
                .entries
                .iter()
                .filter(|e| {
                    !e.is_dir
                        && !matches!(
                            e.kind,
                            ChangeKind::Untracked
                                | ChangeKind::IgnoredOwn
                                | ChangeKind::IgnoredCache
                        )
                })
                .map(|e| e.rel_path.clone())
                .collect();
            let mut seen = BTreeSet::new();
            for list in &mut lists.lists {
                list.paths
                    .retain(|p| live.contains(p) && seen.insert(p.clone()));
            }
            if let Some(active) = lists.lists.iter_mut().find(|l| l.id == lists.active_id) {
                active.paths.extend(live.difference(&seen).cloned());
            }
            lists
                .lists
                .sort_by_key(|l| (l.id != DEFAULT_CHANGELIST_ID, l.name.clone()));
            let branch = repo
                .branch
                .as_ref()
                .and_then(|b| family.branches.get(&format!("refs/heads/{b}")));
            let merge_target = branch.and_then(|b| b.merge_target.clone());
            let mut target_counts = None;
            if let Some(target) = &merge_target {
                let range = format!("HEAD...{target}");
                let out = context.git(
                    &repo.worktree_root,
                    &[
                        "--no-optional-locks",
                        "rev-list",
                        "--left-right",
                        "--count",
                        &range,
                        "--",
                    ],
                )?;
                if out.success {
                    let counts: Vec<usize> = out
                        .stdout_trimmed()
                        .split_whitespace()
                        .filter_map(|s| s.parse().ok())
                        .collect();
                    if counts.len() == 2 {
                        target_counts = Some((counts[0], counts[1]));
                    }
                }
            }
            let remote =
                inspect_remote_ahead_behind(&context, &repo.worktree_root, repo.branch.as_deref())?;
            let store = ShelfStore::new(&context.git_common_dir);
            let mut shelves = vec![];
            for p in [context.git_common_dir.join("vwt"), store.shelves_dir()] {
                match std::fs::symlink_metadata(&p) {
                    Ok(m) if m.is_symlink() || !m.is_dir() => {
                        return Err(vibe_wt::WtError::MergePrecondition {
                            reason: "unsafe shelves directory".into(),
                        });
                    }
                    Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                        return Err(vibe_wt::WtError::MergePrecondition {
                            reason: format!("{}: {e}", p.display()),
                        });
                    }
                    _ => {}
                }
            }
            match std::fs::read_dir(store.shelves_dir()) {
                Ok(entries) => {
                    for entry in entries {
                        let entry = entry.map_err(|e| vibe_wt::WtError::MergePrecondition {
                            reason: format!("{}: {e}", store.shelves_dir().display()),
                        })?;
                        let name = entry.file_name().to_string_lossy().into_owned();
                        if entry
                            .file_type()
                            .map_err(|e| vibe_wt::WtError::MergePrecondition {
                                reason: e.to_string(),
                            })?
                            .is_symlink()
                        {
                            return Err(vibe_wt::WtError::MergePrecondition {
                                reason: "unsafe shelf symlink".into(),
                            });
                        }
                        if name.starts_with(".staging-") {
                            continue;
                        }
                        shelves.push(store.read_manifest(&name)?);
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => {
                    return Err(vibe_wt::WtError::MergePrecondition {
                        reason: format!("{}: {e}", store.shelves_dir().display()),
                    });
                }
            }
            shelves.sort_by(|a, b| a.branch.cmp(&b.branch));
            let recent_messages = context
                .git(
                    &repo.worktree_root,
                    &["--no-optional-locks", "log", "-n", "20", "--format=%B%x1e"],
                )
                .ok()
                .filter(|out| out.success)
                .map(|out| {
                    out.stdout_trimmed()
                        .split('\u{1e}')
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default();
            Ok(Snapshot {
                repo,
                lists,
                place_id,
                place_label,
                merge_target,
                target_counts,
                remote,
                shelves,
                recent_messages,
            })
        })
    }
    pub(crate) fn execute(root: &Path, command: Command) -> WtResult<Reply> {
        match command {
            Command::LoadSnapshot => load(root).map(|s| Reply::Snapshot(Box::new(s))),
            Command::LoadDiff {
                rel_path,
                reveal_secrets,
            } => vibe_wt::git::audit::without_preview_writes(|| {
                let repo = RepoContext::discover(root)?;
                let diff =
                    build_head_to_worktree_diff_view(&repo, root, &rel_path, reveal_secrets)?;
                Ok(Reply::Diff(rel_path, reveal_secrets, diff))
            }),
            Command::RunCommit {
                selection,
                all_paths,
                message,
            } => commit_selected_changes(root, &selection, &all_paths, &message)
                .map(Reply::Committed),
            Command::Mutate { place, operation } => {
                let repo = RepoContext::discover(root)?;
                let store = ChangelistStore::new(&repo.git_common_dir);
                match operation {
                    Mutation::Create(name) => {
                        store.create(&place, &name)?;
                    }
                    Mutation::Rename(id, name) => store.rename(&place, &id, &name)?,
                    Mutation::Delete(id) => store.delete(&place, &id)?,
                    Mutation::Active(id) => store.set_active(&place, &id)?,
                    Mutation::Move(id, path) => store.move_paths(&place, &id, &[path])?,
                    Mutation::Continue => {
                        continue_in_progress_op(root)?;
                    }
                    Mutation::Abort => {
                        abort_in_progress_op(root)?;
                    }
                    Mutation::AddIgnore {
                        path,
                        local_exclude,
                    } => {
                        add_ignore(root, &repo.git_common_dir, &path, local_exclude)?;
                    }
                }
                Ok(Reply::Mutated)
            }
        }
    }
    fn add_ignore(root: &Path, common: &Path, path: &str, local: bool) -> WtResult<()> {
        use std::{
            fs,
            io::{Read, Write},
        };
        let invalid = |reason: &str| vibe_wt::WtError::MergePrecondition {
            reason: reason.into(),
        };
        if path.is_empty()
            || path.contains(['\n', '\r'])
            || Path::new(path).is_absolute()
            || path
                .split('/')
                .any(|p| p.is_empty() || matches!(p, "." | "..") || p.eq_ignore_ascii_case(".git"))
        {
            return Err(invalid("unsafe ignore path"));
        }
        let parent = if local {
            common.join("info")
        } else {
            root.to_path_buf()
        };
        match fs::symlink_metadata(&parent) {
            Ok(m) if m.is_symlink() || !m.is_dir() => return Err(invalid("unsafe ignore parent")),
            Err(e) if local && e.kind() == std::io::ErrorKind::NotFound => fs::create_dir(&parent)
                .map_err(|e| invalid(&format!("{}: {e}", parent.display())))?,
            Err(e) => return Err(invalid(&format!("{}: {e}", parent.display()))),
            _ => {}
        }
        let target = parent.join(if local { "exclude" } else { ".gitignore" });
        match fs::symlink_metadata(&target) {
            Ok(m) if m.is_symlink() || !m.is_file() => return Err(invalid("unsafe ignore target")),
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                return Err(invalid(&format!("{}: {e}", target.display())));
            }
            _ => {}
        }
        let mut pattern = String::from("/");
        for ch in path.chars() {
            if matches!(ch, '!' | '#' | '*' | '?' | '[' | ']' | '\\' | ' ') {
                pattern.push('\\');
            }
            pattern.push(ch);
        }
        let mut options = fs::OpenOptions::new();
        options.read(true).append(true).create(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.custom_flags(libc::O_NOFOLLOW);
        }
        let mut file = options
            .open(&target)
            .map_err(|e| invalid(&format!("{}: {e}", target.display())))?;
        let mut existing = String::new();
        file.read_to_string(&mut existing)
            .map_err(|e| invalid(&format!("{}: {e}", target.display())))?;
        if !existing.lines().any(|line| line == pattern) {
            let addition = format!(
                "{}{pattern}\n",
                if existing.is_empty() || existing.ends_with('\n') {
                    ""
                } else {
                    "\n"
                }
            );
            file.write_all(addition.as_bytes())
                .map_err(|e| invalid(&format!("{}: {e}", target.display())))?;
        }
        Ok(())
    }
}
