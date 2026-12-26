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
fn command(entry: &launcher::Entry, action: Action) -> Option<String> {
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
    let keep = if entry.is_tui() { "off" } else { "on" };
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
                        out.script = service
                            .all()
                            .iter()
                            .find(|r| r.key == key)
                            .and_then(|r| command(r, action));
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
            service.show_all = self.config.extra.launcher.show == "all";
            self.search.launcher = Launcher::open(service);
            self.search.launcher.overrides = self.config.extra.launcher.kind_override.clone();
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
                    "launcher.show",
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
mod tests {
    use super::*;
    use search::{Intent, Scope};
    use std::{
        fs,
        time::{Duration, Instant},
    };

    fn open(dir: &std::path::Path) -> Views {
        let mut service = LauncherService::with_root(
            Default::default(),
            SystemScanEnv {
                path_dirs: vec![dir.into()],
                pathext: vec!["exe".into()],
                xdg_application_dirs: vec![dir.into()],
                ..Default::default()
            },
            || {
                vec![launcher::Entry {
                    key: "installed".into(),
                    name: "Managed".into(),
                    terminal: true,
                    favorite: false,
                    last_started: None,
                    target: Target::InstalledTui,
                }]
            },
            Some(SettingsRoot::new(dir)),
        );
        let mut views = Views::default();
        views.search.launcher = Launcher::open(&mut service);
        let start = Instant::now();
        while !views.search.launcher.poll(&mut service) {
            assert!(start.elapsed() < Duration::from_secs(5));
            std::thread::yield_now();
        }
        views.catalog = Some(service);
        views.search.set(Scope::Launch, "", &[], UiLang::En);
        views
    }
    fn drawer(views: &mut Views, index: isize) {
        views.search.tab();
        views.search.step(index);
        let mut out = Pending::default();
        assert!(!views.search_input(Some(K::Enter), &[], UiLang::En, &mut out));
        assert!(out.script.is_none() && !views.search.actions_open() && !views.config.error);
    }
    #[test]
    fn click_add_tile_opens_picker() {
        use vibe_mux::wm::{self, ArrangementIntention, DesktopIntention, split::SplitNode};
        let tmp = tempfile::tempdir().unwrap();
        fs::write(tmp.path().join("htop.exe"), []).unwrap();
        let mut v = open(tmp.path());
        v.search.set(Scope::Launch, "htop", &[], UiLang::En);
        drawer(&mut v, 5);
        let d = Display {
            width: 120,
            height: 36,
            tier: vibe_tui_kit::UiTier::T3,
            lang: UiLang::Ru,
        };
        v.load_config(d);
        v.page = "search";
        v.search.set(Scope::Launch, "", &[], d.lang);
        let p = wm::project(
            &ArrangementIntention::new(DesktopIntention::Tiled(SplitNode::Leaf(1))),
            wm::Size {
                cols: d.width,
                rows: d.height,
            },
            Default::default(),
            1,
            wm::DEFAULT_MIN_TILE,
        );
        let surface = v.search.surface(d.width, d.height, d.tier, d.lang);
        let a = surface.rect;
        assert_eq!(surface.cells[(21, 9)].symbol(), "+");
        v.pointer_event(
            (0, a.x + 21, a.y + 9),
            &p,
            &mut Default::default(),
            &mut Pending::default(),
            d,
        );
        assert!(v.search.launcher.picking);
        assert!(matches!(
            v.search.activate(),
            Some(Intent::Launch(_, Action::Favorite(true)))
        ));
    }
    #[test]
    fn launch_survives_reload_and_add_tile_pins() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        fs::write(dir.join("w3m.exe"), []).unwrap();
        fs::write(dir.join("htop.exe"), []).unwrap();
        let mut v = open(dir);
        v.search.set(Scope::Launch, "w3m", &[], UiLang::En);
        let mut out = Pending::default();
        assert!(v.search_input(Some(K::Enter), &[], UiLang::En, &mut out));
        let mut entry = v
            .catalog
            .as_ref()
            .unwrap()
            .rows()
            .iter()
            .find(|e| e.name == "w3m")
            .unwrap()
            .clone();
        let Target::System(ref mut sys) = entry.target else {
            panic!()
        };
        sys.terminal = false;
        assert!(
            command(&entry, Action::NewWindow)
                .unwrap()
                .ends_with("remain-on-exit on")
        );
        let Target::System(ref mut sys) = entry.target else {
            panic!()
        };
        sys.terminal = true;
        assert!(
            command(&entry, Action::NewDesktop)
                .unwrap()
                .ends_with("remain-on-exit off")
        );
        assert!(out.script.is_some());
        let mut v = open(dir);
        let stamp = v
            .catalog
            .as_ref()
            .unwrap()
            .rows()
            .iter()
            .find(|e| e.name == "w3m")
            .unwrap()
            .last_started
            .clone()
            .unwrap();
        assert_eq!(stamp.len(), 20);
        v.search.set(Scope::Launch, "w3m", &[], UiLang::En);
        drawer(&mut v, 5);
        v.search.set(Scope::Launch, "", &[], UiLang::En);
        v.search.step(1);
        assert_eq!(v.search.activate(), Some(Intent::AddFavorite));
        v.search_input(Some(K::Enter), &[], UiLang::En, &mut out);
        v.search.set(Scope::Launch, "htop", &[], UiLang::En);
        assert!(matches!(
            v.search.activate(),
            Some(Intent::Launch(_, Action::Favorite(true)))
        ));
        v.search_input(Some(K::Enter), &[], UiLang::En, &mut out);
        assert_eq!(
            open(dir)
                .catalog
                .unwrap()
                .rows()
                .iter()
                .filter(|e| e.favorite)
                .count(),
            2
        );
    }
    // effect-witness: SET-VIBEMUX-LAUNCH-SHOW
    // effect-witness: vibemux.launcher.kind_override
    #[test]
    fn persisted_filters_change_fresh_launch_results() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let path = dir.join("settings.toml");
        let fresh = || {
            let mut v = open(dir);
            v.load_path(
                Display {
                    width: 120,
                    height: 36,
                    tier: vibe_tui_kit::UiTier::T3,
                    lang: UiLang::En,
                },
                Some(path.clone()),
            );
            v.launching = true;
            v.query = "Managed".into();
            v.search_input(None, &[], UiLang::En, &mut Pending::default());
            v
        };
        let mut v = fresh();
        assert!(v.search.activate().is_some());
        v.save_extra("launcher.kind_override", r#"{"installed":"gui"}"#)
            .unwrap();
        let mut v = fresh();
        assert!(v.search.activate().is_none());
        v.toggle_filter(&[], UiLang::En);
        assert!(fresh().search.activate().is_some());
    }
    #[test]
    fn live_gallery_discovery_and_drawer_round_trip() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        for name in ["w3m.exe", "git.exe"] {
            fs::write(dir.join(name), []).unwrap();
        }
        fs::write(
            dir.join("demo.desktop"),
            "[Desktop Entry]\nType=Application\nName=Demo\nExec=demo\nTerminal=false\n",
        )
        .unwrap();
        let mut v = open(dir);
        assert_eq!(v.search.launcher.path_commands.as_deref(), Some("1"));
        assert_eq!(v.search.launcher.hidden_graphical, 1);
        assert_eq!(v.search.activate(), Some(Intent::Command(A::SplitVertical)));
        for lang in [UiLang::En, UiLang::Ru] {
            let layer = v.search.surface(120, 36, vibe_tui_kit::UiTier::T3, lang);
            let text: String = layer.cells.content.iter().map(|c| c.symbol()).collect();
            assert!(text.contains(lang.tr("hidden (1)", "скрыты (1)")));
        }
        v.toggle_filter(&[], UiLang::En);
        assert_eq!(v.search.launcher.hidden_graphical, 0);
        v.search.set(Scope::Launch, "Demo", &[], UiLang::En);
        assert!(v.search.activate().is_some());
        v.toggle_filter(&[], UiLang::En);
        assert!(v.search.activate().is_none());
        v.search.set(Scope::Launch, "git", &[], UiLang::En);
        assert!(
            matches!(v.search.activate(), Some(Intent::Launch(key,_)) if key == "system:path:git")
        );
        v.search.set(Scope::Launch, "w3m", &[], UiLang::En);
        drawer(&mut v, 5);
        let pinned = |v: &Views| {
            v.catalog
                .as_ref()
                .unwrap()
                .rows()
                .iter()
                .any(|r| r.favorite && r.name == "w3m")
        };
        assert!(pinned(&v));
        let mut v = open(dir);
        assert!(pinned(&v));
        drawer(&mut v, 5);
        assert!(!pinned(&v));
        let mut v = open(dir);
        assert!(!pinned(&v));
        v.search.set(Scope::Launch, "w3m", &[], UiLang::En);
        drawer(&mut v, 6);
        assert!(v.search.activate().is_none());
        assert!(
            !open(dir)
                .search
                .launcher
                .details
                .contains_key("system:path:w3m")
        );
    }
}
