//! The application home (the user settings root or a project home) and its
//! single mutation lock.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-059#index");
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-059#project-scope");
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-019#install-root");

use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use specmark::spec;

use crate::error::StateError;

/// An application home: the current user's settings root (`~/.vibe` or
/// `$VIBE_SETTINGS`) or a project home `<project>/vibevm/vibeopt`, threaded in
/// by the caller; this crate never reads the environment itself. Both have
/// the same layout; a project home shares the user home's download/source
/// cache, while mutable build work remains under its own home.
///
/// ```
/// let dir = tempfile::tempdir().unwrap();
/// let settings = vibe_app::SettingsRoot::new(dir.path());
/// assert!(settings.index_path().ends_with("applications/index.json"));
/// assert!(settings.app_sources_cache().ends_with("cache/app-sources"));
/// let _lock = settings.lock().unwrap();
/// assert!(settings.lock().is_err(), "a second mutation is refused");
///
/// let project = vibe_app::SettingsRoot::project(&dir.path().join("p"), &settings);
/// assert!(project.proxy_dir().ends_with("p/vibevm/vibeopt/opt/bin"));
/// assert_eq!(project.app_sources_cache(), settings.app_sources_cache());
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[spec(documents = "spec://org.vibevm.core/vibevm/common/PROP-059#index")]
pub struct SettingsRoot {
    root: PathBuf,
    cache: PathBuf,
    project: bool,
    /// The effective install root store `<base>/opt` vibe itself lives
    /// under, kept only when it differs from `<root>/opt`
    /// (`PROP-019#install-root`).
    install: Option<PathBuf>,
}

/// Held for the duration of one mutating command; dropping it releases the
/// operating-system file lock.
#[derive(Debug)]
#[spec(documents = "spec://org.vibevm.core/vibevm/common/PROP-059#index")]
pub struct MutationLock {
    _file: File,
    home: PathBuf,
}

impl MutationLock {
    /// Check the actual home, including aliases, before a held-lock mutation.
    pub(crate) fn require_home(&self, settings: &SettingsRoot) -> Result<(), StateError> {
        let home = fs::canonicalize(settings.path())
            .map_err(|source| io("resolving", settings.path(), source))?;
        if home != self.home {
            return Err(StateError::ProxyUpgrade {
                path: settings.path().display().to_string(),
                reason: "the mutation lock belongs to another application home".into(),
            });
        }
        Ok(())
    }
}

/// The project home relative to its project root.
pub const PROJECT_HOME: [&str; 2] = ["vibevm", "vibeopt"];

/// The file in an install root store that names the application home its
/// `bin` proxies belong to (`PROP-019#install-root`).
pub const HOME_POINTER: &str = "vibe-app-home.toml";

impl SettingsRoot {
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#index")]
    pub fn new(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
            cache: root.join("cache"),
            project: false,
            install: None,
        }
    }

    /// Make the user home's applications follow vibe's own effective install
    /// root store `store` (`<base>/opt`, `PROP-019#install-root`): new
    /// installations go to the `install-root` library at `store`, and the
    /// PATH proxies to `store/bin`, beside vibe's shims. A store that is
    /// `<settings>/opt` itself changes nothing, and a project home keeps its
    /// own layout (`PROP-019#install-root`).
    ///
    /// ```
    /// let dir = tempfile::tempdir().unwrap();
    /// let plain = vibe_app::SettingsRoot::new(&dir.path().join("settings"));
    /// let same = plain.clone().with_install_root(&dir.path().join("settings/opt"));
    /// assert_eq!(same, plain);
    /// let work = plain.with_install_root(&dir.path().join("Work/opt"));
    /// assert_eq!(work.proxy_dir(), dir.path().join("Work/opt/bin"));
    /// assert_eq!(work.home_proxy_dir(), dir.path().join("settings/opt/bin"));
    /// assert_eq!(work.install_root(), Some(dir.path().join("Work/opt").as_path()));
    /// ```
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-019#install-root")]
    pub fn with_install_root(mut self, store: &Path) -> Self {
        if !self.project && !same_place(store, &self.default_library_path()) {
            self.install = Some(store.to_path_buf());
        }
        self
    }

    /// The install root store the applications follow, when it is not
    /// `<settings>/opt`.
    pub fn install_root(&self) -> Option<&Path> {
        self.install.as_deref()
    }

    /// The project home `<project_root>/vibevm/vibeopt`, sharing the source
    /// cache of `user`; mutable build work stays in the project home.
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#project-scope")]
    pub fn project(project_root: &Path, user: &SettingsRoot) -> Self {
        Self {
            root: PROJECT_HOME
                .iter()
                .fold(project_root.to_path_buf(), |path, part| path.join(part)),
            cache: user.cache.clone(),
            project: true,
            install: None,
        }
    }

    /// Whether this is a project home rather than the user home.
    pub fn is_project(&self) -> bool {
        self.project
    }

    /// The home as an error names it: `the user home`, or `the project home
    /// <path>` (`PROP-059#project-scope`).
    ///
    /// ```
    /// let dir = tempfile::tempdir().unwrap();
    /// let user = vibe_app::SettingsRoot::new(dir.path());
    /// assert_eq!(user.home_name(), "the user home");
    /// let project = vibe_app::SettingsRoot::project(&dir.path().join("p"), &user);
    /// assert!(project.home_name().starts_with("the project home "));
    /// ```
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#project-scope")]
    pub fn home_name(&self) -> String {
        if self.project {
            format!("the project home {}", self.root.display())
        } else {
            "the user home".into()
        }
    }

    pub fn path(&self) -> &Path {
        &self.root
    }

    pub fn applications_dir(&self) -> PathBuf {
        self.root.join("applications")
    }

    /// `<home>/applications/icons`: one directory per installation (named
    /// like its library directory) holding the package-relative icon files
    /// of the application and its launchers (`PROP-059#menu`).
    pub fn app_icons_dir(&self) -> PathBuf {
        self.applications_dir().join("icons")
    }

    pub fn index_path(&self) -> PathBuf {
        self.applications_dir().join("index.json")
    }

    /// `<home>/applications/launchers.toml`: the user's own arrangement over
    /// the launcher catalog — collections, pins and per-launcher overrides
    /// (`PROP-059#launcher-catalog`). Commands write it; no client does.
    pub fn user_launchers_path(&self) -> PathBuf {
        self.applications_dir().join("launchers.toml")
    }

    /// `<home>/applications/revision`: the catalog counter a client compares
    /// instead of refetching the whole document
    /// (`PROP-059#launcher-catalog`).
    pub fn revision_path(&self) -> PathBuf {
        self.applications_dir().join("revision")
    }

    /// `<home>/applications/usage.json`: `starts` and `last_started` per
    /// launcher key. Its own file, so a start never rewrites the index
    /// (`PROP-059#launcher-catalog`).
    pub fn usage_path(&self) -> PathBuf {
        self.applications_dir().join("usage.json")
    }

    /// `<home>/applications/events.jsonl`: one `vibe-app-events/1` line per
    /// change of the home, appended under the mutation lock beside every
    /// revision bump and tailed by `vibe app watch`
    /// (`PROP-059#launcher-runtime`).
    pub fn events_path(&self) -> PathBuf {
        self.applications_dir().join("events.jsonl")
    }

    /// `<home>/applications/running`: one `<pid>.json` per launcher a
    /// detached start left running (`PROP-059#launcher-runtime`).
    pub fn running_dir(&self) -> PathBuf {
        self.applications_dir().join("running")
    }

    /// `<home>/applications/exported.json`: every system file an export of
    /// the catalog wrote, so a later export prunes and an uninstall removes
    /// exactly those (`PROP-059#launcher-runtime`).
    pub fn exported_path(&self) -> PathBuf {
        self.applications_dir().join("exported.json")
    }

    /// `<home>/applications/runners.toml`: the schema-1 receipt ledger of
    /// installed wrapper binaries and managed scripts (`PROP-059#launcher-runtime`).
    ///
    /// ```
    /// let dir = tempfile::tempdir().unwrap();
    /// let settings = vibe_app::SettingsRoot::new(dir.path());
    /// assert!(settings.runners_path().ends_with("applications/runners.toml"));
    /// ```
    pub fn runners_path(&self) -> PathBuf {
        self.applications_dir().join("runners.toml")
    }

    pub fn storage_path(&self) -> PathBuf {
        self.root.join("storage.toml")
    }

    pub fn default_library_path(&self) -> PathBuf {
        self.root.join("opt")
    }

    /// Where every reserved command has its PATH proxy: `<store>/bin` of
    /// the install root the applications follow, else `<settings>/opt/bin`.
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#proxy")]
    pub fn proxy_dir(&self) -> PathBuf {
        match &self.install {
            Some(store) => store.join("bin"),
            None => self.home_proxy_dir(),
        }
    }

    /// `<settings>/opt/bin`, the home's own proxy directory: the PATH proxy
    /// directory without an install root, and where proxies written before
    /// the applications followed one still are.
    pub fn home_proxy_dir(&self) -> PathBuf {
        self.root.join("opt").join("bin")
    }

    /// Where every slot that exposes payload directories keeps its links:
    /// `<store>/paths` of the install root the applications follow, else
    /// `<settings>/opt/paths` — the sibling of [`Self::proxy_dir`], so the
    /// two PATH surfaces live under one root (`PROP-059#path-directories`).
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#path-directories")]
    pub fn path_links_dir(&self) -> PathBuf {
        match &self.install {
            Some(store) => store.join("paths"),
            None => self.root.join("opt").join("paths"),
        }
    }

    /// `<paths>/<slot>`: the directory holding one slot's links, one per
    /// declared payload directory.
    pub fn slot_links_dir(&self, slot: &str) -> PathBuf {
        self.path_links_dir().join(slot)
    }

    /// `<paths>/<slot>/<index>`: the link that exposes the slot's default
    /// provider's payload directory number `index` on PATH.
    pub fn slot_link_path(&self, slot: &str, index: u32) -> PathBuf {
        self.slot_links_dir(slot).join(index.to_string())
    }

    /// `<store>/vibe-app-home.toml`, naming this home for the proxies in
    /// `<store>/bin` (only with an install root).
    pub fn home_pointer_path(&self) -> Option<PathBuf> {
        self.install.as_ref().map(|store| store.join(HOME_POINTER))
    }

    /// `<settings>/cache/app-sources`: verified `source_build` downloads,
    /// one `<sha256>/<filename>` per input (the user home's for a project).
    pub fn app_sources_cache(&self) -> PathBuf {
        self.cache.join("app-sources")
    }

    /// `<home>/cache/app-work` (a project home keeps its own work directories;
    /// only the sources cache is shared): one step work directory per
    /// installation key (`PROP-065#execution`); a failed sequence leaves
    /// its directory and `steps.json` here for inspection and `--resume`.
    pub fn app_work_dir(&self) -> PathBuf {
        self.root.join("cache").join("app-work")
    }

    /// `<home>/cache/app-migrate`: one directory per migrated slot, then
    /// one per version pair, then one per run — the shared work directory
    /// `vibe app migrate` hands its export and import steps
    /// (`PROP-075#MIGRATION-DECLARATION`). Always kept, success or
    /// failure, because it is the evidence of what was and was not
    /// carried; `vibe app work` lists and cleans it.
    pub fn app_migrate_dir(&self) -> PathBuf {
        self.root.join("cache").join("app-migrate")
    }

    /// `<home>/cache/app-ecosystem`: one directory per slot, then one per
    /// version, then one per run — the work directory an ecosystem
    /// adapter's verb runs in (`PROP-075#ECOSYSTEM-ADAPTER`). Kept on
    /// success and on failure as a migration's is, because it holds the
    /// verb's log and the answer file a `list` verb wrote; `vibe app work`
    /// lists and cleans it.
    pub fn app_ecosystem_dir(&self) -> PathBuf {
        self.root.join("cache").join("app-ecosystem")
    }

    /// `<home>/cache/app-proxies/<dir>/bin`: the PATH proxies of one
    /// installation's public commands, put on the PATH of a session
    /// (`vibe shell --with`) or of a requiring step instead of `opt/bin`
    /// (`PROP-059#hidden-installations`, `PROP-065#app-dependencies`).
    pub fn app_proxies_dir(&self) -> PathBuf {
        self.root.join("cache").join("app-proxies")
    }

    /// `<home>/cache/app-runs`: one directory per installation key holding
    /// a record per run, newest last (`PROP-065#runs`).
    pub fn app_runs_dir(&self) -> PathBuf {
        self.root.join("cache").join("app-runs")
    }

    /// `<home>/cache/version-files.json`: the version-file search's
    /// resolution cache, keyed by the modification time and size of every
    /// file consulted (`PROP-075#VERSION-FILE-FORMATS`). A pure cache —
    /// deleting it costs one re-read.
    pub fn version_files_cache_path(&self) -> PathBuf {
        self.root.join("cache").join("version-files.json")
    }

    /// `<settings>/agents.toml`, the agent hook registry (`PROP-064`). The
    /// caller reads it from the user home also when installing into a
    /// project home, so a project inherits the user's agents.
    pub fn agents_path(&self) -> PathBuf {
        self.root.join("agents.toml")
    }

    /// Take the `applications/.mutation.lock` exclusive lock, creating the
    /// state directory on first use. A lock another command holds is
    /// refused, never awaited: only a bounded [`LOCK_RETRY_WINDOW`] passes
    /// before the refusal.
    ///
    /// The window exists because the lock belongs to the open file
    /// description, not to the descriptor. A child spawned while the lock is
    /// held shares that description between `fork` and `exec` (the
    /// descriptor is close-on-exec, so the share ends at `exec`), and a lock
    /// attempt in that instant is refused although the holder has already
    /// released it. A long-lived client that locks the same home twice
    /// around a spawn would see `locked` for nothing. Of the two cures —
    /// retrying briefly, or spawning children so they never inherit the
    /// description — the retry was chosen (B-228): it covers every caller
    /// here and leaves how children are spawned alone.
    pub fn lock(&self) -> Result<MutationLock, StateError> {
        self.lock_within(LOCK_RETRY_WINDOW)
    }

    /// [`Self::lock`] with an explicit retry window; the tests pass zero to
    /// show the fork window refusing without the retry.
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#index")]
    pub(crate) fn lock_within(&self, window: Duration) -> Result<MutationLock, StateError> {
        let dir = self.applications_dir();
        fs::create_dir_all(&dir).map_err(|source| io("creating", &dir, source))?;
        let path = dir.join(".mutation.lock");
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(&path)
            .map_err(|source| io("opening", &path, source))?;
        let deadline = Instant::now() + window;
        loop {
            match file.try_lock() {
                Ok(()) => {
                    let home = fs::canonicalize(self.path())
                        .map_err(|source| io("resolving", self.path(), source))?;
                    return Ok(MutationLock { _file: file, home });
                }
                Err(TryLockError::WouldBlock) if Instant::now() < deadline => {
                    std::thread::sleep(LOCK_RETRY_POLL);
                }
                Err(_) => {
                    return Err(StateError::Locked {
                        path: path.display().to_string(),
                    });
                }
            }
        }
    }
}

/// Whether two directories are the same place: equal as written, or equal
/// once both resolve.
pub(crate) fn same_place(a: &Path, b: &Path) -> bool {
    a == b
        || matches!(
            (fs::canonicalize(a), fs::canonicalize(b)),
            (Ok(a), Ok(b)) if a == b
        )
}

/// How long [`SettingsRoot::lock`] keeps retrying before it refuses. A
/// fork-to-exec window lasts microseconds, a loaded machine stretches it to
/// a few milliseconds; 50 ms covers that and is still too short for a person
/// to notice when a real holder makes the command refuse.
pub(crate) const LOCK_RETRY_WINDOW: Duration = Duration::from_millis(50);

/// The pause between attempts inside [`LOCK_RETRY_WINDOW`]: short against
/// the window, long enough not to spin a core.
pub(crate) const LOCK_RETRY_POLL: Duration = Duration::from_millis(2);

pub(crate) fn io(action: &'static str, path: &Path, source: std::io::Error) -> StateError {
    StateError::Io {
        action,
        path: path.display().to_string(),
        source,
    }
}

/// Replace `path` atomically: write a sibling, flush it, rename it over.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#principle")]
pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), StateError> {
    let parent = path.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(parent).map_err(|source| io("creating", parent, source))?;
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let sibling = parent.join(format!(".{name}.{}.tmp", std::process::id()));
    let mut file = File::create(&sibling).map_err(|source| io("writing", &sibling, source))?;
    file.write_all(bytes)
        .and_then(|()| file.sync_all())
        .map_err(|source| io("writing", &sibling, source))?;
    drop(file);
    fs::rename(&sibling, path).map_err(|source| {
        let _ = fs::remove_file(&sibling);
        io("replacing", path, source)
    })
}

#[cfg(test)]
mod tests {
    use std::process::{Command, Stdio};
    use std::sync::mpsc;

    use super::*;

    /// `exec`, so killing the child kills the process that holds its stdin
    /// rather than a shell whose forked `sleep` would keep holding it.
    fn sleeper() -> Command {
        let mut command = Command::new("sh");
        command.args(["-c", "exec sleep 0.2"]);
        command
    }

    /// The fork window itself lasts microseconds, so a child that took the
    /// lock file as its stdin stands in for one caught between `fork` and
    /// `exec`: it shares the open file description for as long as it lives.
    #[test]
    #[cfg_attr(
        windows,
        ignore = "no fork window on Windows: a spawned child inherits no lock"
    )]
    fn a_lock_shared_with_a_child_is_retried_rather_than_refused() {
        let dir = tempfile::tempdir().unwrap();
        let settings = SettingsRoot::new(dir.path());

        // The ordinary shape: lock, spawn, release, lock again at once.
        let held = settings.lock().unwrap();
        let mut plain = sleeper().spawn().unwrap();
        drop(held);
        drop(settings.lock().expect("the release is seen at once"));
        plain.wait().unwrap();

        let held = settings.lock().unwrap();
        let shared = held._file.try_clone().unwrap();
        let mut child = sleeper().stdin(Stdio::from(shared)).spawn().unwrap();
        drop(held);
        assert!(
            matches!(
                settings.lock_within(Duration::ZERO),
                Err(StateError::Locked { .. })
            ),
            "without the retry a released lock still shared by a child is refused"
        );

        // The child lets go while `lock()` is already retrying.
        let (ready, go) = mpsc::channel();
        let releaser = std::thread::spawn(move || {
            go.recv().unwrap();
            // A lag past the first attempt, so only the retry can succeed.
            std::thread::sleep(LOCK_RETRY_POLL * 3);
            child.kill().unwrap();
            child.wait().unwrap();
        });
        ready.send(()).unwrap();
        assert!(
            settings.lock().is_ok(),
            "the retry outlasts the shared instant"
        );
        releaser.join().unwrap();
    }

    #[test]
    fn a_lock_still_held_after_the_window_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let settings = SettingsRoot::new(dir.path());
        let _held = settings.lock().unwrap();
        let started = Instant::now();
        assert!(matches!(settings.lock(), Err(StateError::Locked { .. })));
        assert!(started.elapsed() >= LOCK_RETRY_WINDOW);
    }
}
