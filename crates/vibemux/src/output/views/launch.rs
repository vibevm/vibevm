#![deny(unsafe_code)]
use super::*;
use crate::{
    services::launcher::{self, LauncherService, Target},
    shell::nav::launcher::{LaunchAction as Action, Launcher},
};
use std::{env, path::PathBuf};
use vibe_app::{Index, LauncherCatalog, SettingsRoot, Storage, SystemCatalogCache, SystemScanEnv};

fn discovery() -> LauncherService {
    let paths = |key| {
        env::var_os(key)
            .map(|p| {
                env::split_paths(&p)
                    .filter(|p| p.is_absolute())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
    };
    let mut dirs = paths("XDG_DATA_DIRS");
    if dirs.is_empty() && cfg!(unix) {
        dirs.extend([
            PathBuf::from("/usr/local/share"),
            PathBuf::from("/usr/share"),
        ]);
    }
    if let Some(home) = env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|p| PathBuf::from(p).join(".local/share")))
    {
        dirs.insert(0, home);
    }
    let scan = SystemScanEnv {
        path_dirs: paths("PATH"),
        xdg_application_dirs: dirs.into_iter().map(|p| p.join("applications")).collect(),
        macos_app_dirs: if cfg!(target_os = "macos") {
            vec!["/Applications".into()]
        } else {
            vec![]
        },
        windows_start_menu_dirs: ["APPDATA", "PROGRAMDATA"]
            .into_iter()
            .filter_map(env::var_os)
            .map(|p| PathBuf::from(p).join("Microsoft/Windows/Start Menu/Programs"))
            .collect(),
        pathext: env::var("PATHEXT")
            .unwrap_or_default()
            .split(';')
            .filter(|ext| !ext.is_empty())
            .map(str::to_owned)
            .collect(),
        ..Default::default()
    };
    let settings = super::config::root().map(|path| SettingsRoot::new(&path));
    let source = settings.clone();
    LauncherService::with_root(
        SystemCatalogCache::default(),
        scan,
        move || {
            let Some(root) = source.as_ref() else {
                return vec![];
            };

            let (Ok(i), Ok(s), Ok(c)) = (
                Index::load(root),
                Storage::load(root),
                LauncherCatalog::load(root),
            ) else {
                return vec![];
            };
            launcher::installed(&i, &s, &c, env::current_dir().ok().as_deref())
        },
        settings,
    )
}
pub(super) fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}
pub(super) fn grid_commands(
    prefs: &VibemuxSettings,
    spec: &vibe_mux::wm::grid::GridSpec,
    targets: &[PaneId],
    out: &mut Pending,
) {
    // Resolution strips repository commands before gallery construction, not L1.
    if let Some(script) = out.script.as_mut() {
        let mut slots: Vec<_> = spec.slots.iter().collect();
        slots.sort_by_key(|s| s.fill_order);
        for (i, (slot, pane)) in slots.into_iter().zip(targets).enumerate() {
            if let Some(cmd) = slot
                .start_cmd
                .as_deref()
                .or_else(|| (i == 0).then(|| prefs.start_cmd(&spec.id)).flatten())
                .filter(|cmd| !cmd.trim().is_empty() && !cmd.contains(['\n', '\r', '\0']))
            {
                script.push_str(&format!(" ; respawn-pane -k -t {pane} {}", quote(cmd)));
            }
        }
    }
}
fn command(entry: &launcher::Entry, action: Action, kind: Option<&str>) -> Option<String> {
    let argv = match &entry.target {
        Target::System(s) => {
            let mut args = vec![s.executable.to_str()?.to_owned()];
            args.extend(s.args.clone());
            args
        }
        _ => {
            let vibe_app::LauncherKey::Installed { package, id } =
                vibe_app::LauncherKey::parse(&entry.key)?
            else {
                return None;
            };
            vec!["vibe".into(), "app".into(), "run".into(), package, id]
        }
    };
    if argv.iter().any(|a| a.contains(['\n', '\r', '\0'])) {
        return None;
    }
    let shell = argv.iter().map(|s| quote(s)).collect::<Vec<_>>().join(" ");
    let op = match action {
        Action::NewDesktop => "new-window",
        Action::NewWindow | Action::GridSlot | Action::Floating => "split-window",
        _ => return None,
    };
    let after = if action == Action::Floating {
        " ; toggle-floating"
    } else {
        ""
    };
    let keep = if kind.map_or_else(|| entry.is_tui(), |k| k.eq_ignore_ascii_case("tui")) {
        "off"
    } else {
        "on"
    };
    Some(format!(
        "{op} {} ; set-option -p remain-on-exit {keep}{after}",
        quote(&shell)
    ))
}
impl Views {
    pub(super) fn pick_favorite(&mut self, items: &[search::Item], lang: UiLang) {
        self.search.launcher.picking = true;
        self.search.set(search::Scope::Launch, "", items, lang);
    }
    // Consume a toggle before collecting items so both badge and preview use the new draft.
    pub(super) fn inline_setting(
        &mut self,
        code: Option<K>,
        lang: UiLang,
        readonly: bool,
    ) -> Option<K> {
        let key = code?;
        if key == K::Char(' ')
            && let Some(search::Intent::Setting(field)) = self.search.activate()
            && field.inline_toggle()
            && (self.search_navigated
                || self.replace_query
                || !field
                    .descriptor()
                    .label(lang)
                    .to_lowercase()
                    .contains(&format!("{} ", self.query.to_lowercase())))
            && let Some(page) = &mut self.settings
        {
            if readonly {
                self.local.blocked();
            } else {
                let previous = page.draft;
                let intent = page.activate(field);
                self.apply_setting(intent);
                if self.config.error || self.config.mouse_error {
                    self.settings.as_mut().unwrap().draft = previous;
                }
                self.replace_query = true;
            }
            return None;
        }
        if matches!(key, K::Char(_)) && self.replace_query {
            self.query.clear();
        }
        self.replace_query = false;
        self.search_navigated = matches!(key, K::Up | K::Down);
        Some(key)
    }
    pub(super) fn search_input(
        &mut self,
        code: Option<K>,
        items: &[search::Item],
        lang: UiLang,
        out: &mut Pending,
    ) -> bool {
        use search::{Intent, Scope};
        let launch = self.search.scope() == Scope::Launch;
        let panel = self.search.actions_open();
        let first = self.search.first_run() && !panel;
        let shortcut = match code {
            Some(K::Char('p' | 'P'))
                if first && matches!(self.search.activate(), Some(Intent::Launch(..))) =>
            {
                Some(Action::Favorite(true))
            }
            Some(K::Char(c)) if panel => match c.to_ascii_lowercase() {
                's' => Some(Action::NewDesktop),
                'g' => Some(Action::GridSlot),
                'f' => Some(Action::Floating),
                _ => None,
            },
            _ => None,
        };
        match code {
            Some(K::Left) if first => self.search.step(-1),
            Some(K::Right) if first => self.search.step(1),
            Some(K::Tab)
                if first && !matches!(self.search.activate(), Some(Intent::Launch(..))) => {}
            Some(K::Up) => self.search.step(-1),
            Some(K::Down) => self.search.step(1),
            Some(K::Tab | K::Right)
                if launch
                    && !self.search.launcher.picking
                    && matches!(self.search.activate(), Some(Intent::Launch(..))) =>
            {
                self.search.tab()
            }
            Some(K::Left) if panel => self.search.tab(),
            Some(K::Tab | K::BackTab) => {
                self.search
                    .cycle_scope(code == Some(K::BackTab), items, lang)
            }
            Some(K::Char('t')) if launch && self.filter_key => self.toggle_filter(items, lang),
            Some(K::Enter) | Some(K::Char(_)) if code == Some(K::Enter) || shortcut.is_some() => {
                let intent = self.search.activate();
                match intent {
                    Some(Intent::AddFavorite) => {
                        self.pick_favorite(items, lang);
                        return false;
                    }
                    Some(Intent::Launch(key, action)) => {
                        let Some(service) = &mut self.catalog else {
                            return false;
                        };
                        let action = shortcut.unwrap_or(action);
                        let edit = match action {
                            Action::Favorite(pin) => Some(launcher::Edit::Favorite(pin)),
                            Action::Hide => Some(launcher::Edit::Hide),
                            _ => None,
                        };
                        if let Some(edit) = edit {
                            if service.edit(key, edit).is_err() {
                                self.config.error = true;
                            }
                            if self.search.launcher.picking {
                                self.search.launcher.picking = false;
                                self.query.clear();
                                self.search.set(Scope::Launch, "", items, lang);
                            }
                            self.search.launcher.sync(service);
                            self.search.refresh(items, lang);
                            return false;
                        }
                        out.script = service.all().iter().find(|r| r.key == key).and_then(|r| {
                            command(
                                r,
                                action,
                                self.config.extra.kinds.get(&key).map(String::as_str),
                            )
                        });
                        if out.script.is_none() {
                            return false;
                        }
                        service.record_launch(&key);
                        self.search.launcher.sync(service);
                        self.close();
                    }
                    Some(Intent::Setting(setting)) => {
                        self.close();
                        if let Some(page) = &mut self.settings {
                            page.selected = setting;
                        }
                        self.page = "settings";
                    }
                    Some(Intent::Session(id)) => {
                        out.script = Some(format!("switch-client -t {id}"));
                        self.close();
                    }
                    Some(Intent::Grid(layout)) => {
                        out.script = Some(format!("select-layout {}", quote(&layout)));
                        self.close();
                    }
                    Some(Intent::Desktop(id) | Intent::Window(id) | Intent::WindowText(id)) => {
                        out.script = Some(format!("select-window -t {id}"));
                        self.close();
                    }
                    Some(Intent::Command(a)) => {
                        self.close();
                        self.action(a, out);
                    }
                    _ => self.close(),
                }
                return true;
            }
            Some(c) if !panel => {
                match c {
                    K::Char(c) => self.query.push(c),
                    K::Backspace => {
                        self.query.pop();
                    }
                    _ => (),
                };
                self.search
                    .set(self.search.scope(), &self.query, items, lang);
            }
            None if !launch => self.search.refresh(items, lang),
            _ => (),
        }
        if self.launching || (!launch && self.search.scope() == Scope::Launch) {
            self.launching = false;
            let desktop = self.search.launcher.desktop;
            let service = self.catalog.get_or_insert_with(discovery);
            service.show_all = self.config.extra.launch_filter == "all";
            self.search.launcher = Launcher::open(service);
            self.search.launcher.overrides = self.config.extra.kinds.clone();
            self.search.launcher.desktop = desktop;
            self.search.set(Scope::Launch, &self.query, items, lang);
        }
        if self.search.scope() == Scope::Launch
            && !self.search.actions_open()
            && let Some(service) = &mut self.catalog
            && self.search.launcher.poll(service)
        {
            self.search.refresh(items, lang);
        }
        false
    }
    fn toggle_filter(&mut self, items: &[search::Item], lang: UiLang) {
        self.search.launcher.toggle(self.catalog.as_mut());
        if self.preferences.is_some()
            && self
                .save_extra(
                    "launch.show",
                    if self.catalog.as_ref().is_some_and(|s| s.show_all) {
                        "all"
                    } else {
                        "terminal"
                    },
                )
                .is_err()
        {
            self.config.error = true;
        }
        self.search.refresh(items, lang);
    }
}

#[cfg(test)]
mod tests;
