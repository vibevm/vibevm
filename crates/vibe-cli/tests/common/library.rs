use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Output;

use super::UserScratch;

pub const LIBRARY: [&str; 6] = [
    "--json",
    "--unattended",
    "--invoked-by",
    "vibevm-app",
    "--agent-mode",
    "agent",
];
pub const LIBRARY_RUN: [&str; 8] = [
    "--json",
    "--progress-format",
    "json",
    "--unattended",
    "--agent-mode",
    "cli",
    "--invoked-by",
    "vibevm-app",
];
pub const WAL_PIN: &str = "org.vibevm.world/wal@=1.0.12";

fn file_url(dir: &Path) -> String {
    let mut s = dir.to_string_lossy().replace('\\', "/");
    if let Some(stripped) = s.strip_prefix("//?/") {
        s = stripped.to_string();
    }
    if !s.starts_with('/') {
        s.insert(0, '/');
    }
    format!("file://{s}")
}

pub struct LibraryProject {
    pub user: UserScratch,
    pub root: tempfile::TempDir,
    pub project: PathBuf,
    pub init: String,
}

impl LibraryProject {
    pub fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let project = root.path().join("proj");
        let user = UserScratch::new();
        let mut this = Self {
            user,
            root,
            project,
            init: String::new(),
        };
        this.init = this.run(&["init", "--path", this.path(), "--name", "demo", "--offline"]);
        let registry = super::make_wal_dir_registry(this.root.path());
        let mut manifest = OpenOptions::new()
            .append(true)
            .open(this.project.join("vibe.toml"))
            .unwrap();
        writeln!(
            manifest,
            "\n[[registry]]\nname = \"local\"\nurl = \"{}\"",
            file_url(&registry)
        )
        .unwrap();
        this
    }

    pub fn path(&self) -> &str {
        self.project.to_str().unwrap()
    }

    pub fn output(&self, args: &[&str]) -> Output {
        self.user.vibe().args(args).args(LIBRARY).output().unwrap()
    }

    pub fn run(&self, args: &[&str]) -> String {
        let out = self.output(args);
        assert!(
            out.status.success() && out.stderr.is_empty(),
            "vibe {args:?}: {}\nstdout: {}\nstderr: {}",
            out.status,
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    }

    pub fn install_wal(&self) -> String {
        self.run(&["install", WAL_PIN, "--path", self.path(), "--offline"])
    }
}
