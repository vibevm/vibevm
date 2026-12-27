#![deny(unsafe_code)]
use crate::{
    backends::third_party::private_folder,
    launch_seam::{
        EnvPolicy, LaunchError, LaunchSpec, ProcessExecutor, ProcessHandle, PromptChannel,
        StdioMode,
    },
};
use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};
use tempfile::TempDir;
pub fn system(ru: bool) -> &'static str {
    if ru { "Системный" } else { "System" }
}
pub fn history_purpose(ru: bool) -> &'static str {
    if ru {
        "общая история"
    } else {
        "shared history"
    }
}
#[derive(Default)]
pub struct Route {
    active: Option<String>,
    pending: bool,
    unknown: bool,
    owed: bool,
    revision: u64,
}
impl Route {
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn active(&self) -> Option<&str> {
        self.active.as_deref()
    }
    pub fn background_ready(&mut self) -> bool {
        if self.pending || self.unknown {
            self.owed = true;
            false
        } else {
            true
        }
    }
    pub fn begin(&mut self) -> io::Result<u64> {
        if self.pending {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        self.revision += 1;
        self.pending = true;
        Ok(self.revision)
    }
    pub fn settle(
        &mut self,
        revision: u64,
        selection: Result<Option<String>, bool>,
    ) -> io::Result<bool> {
        if !self.pending || revision != self.revision {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        self.pending = false;
        match selection {
            Ok(id) => {
                self.active = id;
                self.unknown = false
            }
            Err(restored) => self.unknown = !restored,
        }
        Ok(!self.unknown && std::mem::take(&mut self.owed))
    }
}
struct Profile {
    identity: String,
    label: String,
    path: PathBuf,
}
/// Construct with the existing host-owned data directory, never a provider config directory.
pub struct Homes {
    root: PathBuf,
    profiles: BTreeMap<String, Profile>,
    pub route: Route,
    pub shared_history: bool,
    login: Option<Login>,
}
impl Homes {
    pub fn new(data: &Path) -> io::Result<Self> {
        let root = data.canonicalize()?;
        if !root.is_dir()
            || root
                .components()
                .any(|c| c.as_os_str().eq_ignore_ascii_case(".claude"))
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        Ok(Self {
            root,
            profiles: BTreeMap::new(),
            route: Route::default(),
            shared_history: false,
            login: None,
        })
    }
    pub fn register(&mut self, id: &str, label: &str, identity: &str) -> io::Result<PathBuf> {
        if id.is_empty()
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
            || identity.trim().is_empty()
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        if self.profiles.contains_key(id)
            || self
                .profiles
                .values()
                .any(|p| p.identity.eq_ignore_ascii_case(identity.trim()))
        {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        let path = self.root.join(format!("claude-{id}"));
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&path)?;
        self.profiles.insert(
            id.into(),
            Profile {
                identity: identity.trim().into(),
                label: label.into(),
                path: path.clone(),
            },
        );
        Ok(path)
    }
    pub fn list(&self) -> impl Iterator<Item = (&str, &str)> {
        self.profiles
            .iter()
            .map(|(id, p)| (id.as_str(), p.label.as_str()))
    }
    pub fn rename(&mut self, id: &str, label: String) -> io::Result<()> {
        self.profiles
            .get_mut(id)
            .ok_or(io::ErrorKind::NotFound)?
            .label = label;
        Ok(())
    }
    pub fn remove(&mut self, id: &str, confirmed: bool, in_use: bool) -> io::Result<()> {
        if !confirmed {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        if in_use
            || self.route.pending
            || self.route.active() == Some(id)
            || self.login.as_ref().is_some_and(|l| l.account == id)
        {
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "Stop the running session and switch accounts first",
            ));
        }
        let p = self.profiles.get(id).ok_or(io::ErrorKind::NotFound)?;
        fs::remove_dir_all(&p.path)?;
        self.profiles.remove(id);
        Ok(())
    }
    pub fn apply(&self, spec: &mut LaunchSpec) -> io::Result<()> {
        if self.route.unknown || self.route.pending {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        let home = self
            .route
            .active()
            .map(|id| self.profiles.get(id).ok_or(io::ErrorKind::NotFound))
            .transpose()?;
        spec.env
            .retain(|key, _| !key.eq_ignore_ascii_case("CLAUDE_CONFIG_DIR"));
        if let EnvPolicy::AllowList(keys) = &mut spec.policy {
            keys.retain(|key| !key.eq_ignore_ascii_case("CLAUDE_CONFIG_DIR"))
        }
        if let Some(p) = home {
            if p.path.canonicalize()? != p.path {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
            spec.env.insert(
                "CLAUDE_CONFIG_DIR".into(),
                p.path.to_str().ok_or(io::ErrorKind::InvalidData)?.into(),
            );
        }
        Ok(())
    }
    pub fn begin_login(
        &mut self,
        id: &str,
        local_client: bool,
        mut spec: LaunchSpec,
        executor: &dyn ProcessExecutor,
    ) -> Result<&mut dyn ProcessHandle, LaunchError> {
        if !local_client || spec.host_target.0 != "local" || !self.profiles.contains_key(id) {
            return Err(LaunchError::Unsupported);
        }
        self.cancel_login();
        let dir = private_folder()?;
        spec.cwd = dir.path().into();
        spec.policy = EnvPolicy::Clear;
        spec.prompt = PromptChannel::None;
        spec.stdio = StdioMode::Pipes;
        spec.args = vec!["auth".into(), "login".into()];
        spec.env.retain(|k, _| {
            matches!(
                k.to_ascii_uppercase().as_str(),
                "HTTP_PROXY" | "HTTPS_PROXY" | "NO_PROXY" | "PATH" | "SYSTEMROOT" | "HOME" | "LANG"
            )
        });
        spec.env.insert(
            "CLAUDE_CONFIG_DIR".into(),
            dir.path().to_str().ok_or(LaunchError::Invalid)?.into(),
        );
        let child = executor.spawn(spec)?;
        let login = self.login.insert(Login {
            account: id.into(),
            child,
            dir,
        });
        Ok(login.child.as_mut())
    }
    pub fn cancel_login(&mut self) {
        self.login.take();
    }
    /// Host validates identity and atomically promotes staged credentials only after successful exit.
    pub fn finish_login(
        &mut self,
        promote: impl FnOnce(&Path, &Path, &str) -> io::Result<()>,
    ) -> io::Result<()> {
        let login = self.login.as_mut().ok_or(io::ErrorKind::NotFound)?;
        let exit = login.child.try_wait()?.ok_or(io::ErrorKind::WouldBlock)?;
        let login = self.login.take().unwrap();
        if exit.code != Some(0) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let p = &self.profiles[&login.account];
        if p.path.canonicalize()? != p.path {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        promote(login.dir.path(), &p.path, &p.identity)
    }
}
struct Login {
    account: String,
    child: Box<dyn ProcessHandle>,
    dir: TempDir,
}
impl Drop for Login {
    fn drop(&mut self) {
        if self.child.alive().unwrap_or(true) {
            let _ = self.child.kill();
        }
        let _ = self.child.wait();
    }
}
#[derive(Debug, PartialEq, Eq)]
pub enum Reset {
    Denied,
    ChooseKind,
    Confirm(String),
    Spend,
}
pub fn reset(
    privileged_local: bool,
    kinds: usize,
    remaining: u32,
    skip: bool,
    confirmed: bool,
    ru: bool,
) -> Reset {
    if !privileged_local || remaining == 0 || kinds == 0 {
        return Reset::Denied;
    }
    if kinds != 1 {
        return Reset::ChooseKind;
    }
    if skip || confirmed {
        return Reset::Spend;
    }
    Reset::Confirm(if ru {
        format!("Потратить сброс лимита? Осталось: {remaining}")
    } else {
        format!("Spend a limit reset? Remaining: {remaining}")
    })
}
