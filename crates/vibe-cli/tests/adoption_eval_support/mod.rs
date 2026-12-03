//! Trusted Rust collectors; case and oracle files are data, never command plans.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-095#DESLOP-EVAL-CORPUS");
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Output},
};
use tempfile::TempDir;
use vibe_workspace::vibedeps::sha256_bytes;

pub const SUITE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/vibesdd-adoption-evals"
);

pub struct Case<'a> {
    pub suite: &'a Path,
    pub id: &'a str,
    track: &'a str,
    pub run: TempDir,
    arms: Vec<Value>,
}

pub struct Arm {
    id: String,
    root: PathBuf,
    sandbox: TempDir,
    artifacts: Vec<Value>,
    commands: Vec<Value>,
}

fn label(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
}

impl<'a> Case<'a> {
    pub fn new(suite: &'a Path, id: &'a str, track: &'a str) -> Result<Self> {
        Ok(Self {
            suite,
            id,
            track,
            run: tempfile::tempdir()?,
            arms: Vec::new(),
        })
    }

    pub fn arm(&self, id: &str) -> Result<Arm> {
        ensure!(label(id), "invalid arm name");
        let root = self.run.path().join(id);
        fs::create_dir(&root)?;
        let sandbox = tempfile::tempdir()?;
        for dir in ["consumer", "home"] {
            fs::create_dir(sandbox.path().join(dir))?;
        }
        Ok(Arm {
            id: id.into(),
            root,
            sandbox,
            commands: vec![],
            artifacts: vec![],
        })
    }

    pub fn finish_arm(&mut self, arm: Arm) -> Result<()> {
        ensure!(arm.root == self.run.path().join(&arm.id));
        self.arms
            .push(json!({"id":arm.id, "commands":arm.commands, "artifacts":arm.artifacts}));
        Ok(())
    }

    pub fn seal(&self) -> Result<()> {
        let run = json!({"schema":1,"case_id":self.id,"track":self.track,"arms":self.arms});
        fs::File::create_new(self.run.path().join("run.json"))?
            .write_all(&serde_json::to_vec(&run)?)?;
        Ok(())
    }
}

impl Arm {
    pub fn consumer(&self) -> PathBuf {
        self.sandbox.path().join("consumer")
    }

    pub fn artifact(&mut self, role: &str, data: &[u8]) -> Result<String> {
        ensure!(label(role), "invalid role");
        fs::File::create_new(self.root.join(role))?.write_all(data)?;
        let path = format!("{}/{role}", self.id);
        self.artifacts
            .push(json!({"role":role,"path":path,"sha256":sha256_bytes(data)}));
        Ok(path)
    }
}

/// The Rust test supplies the arguments; every command targets the same disposable arm.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-095#DESLOP-EVAL-CORPUS")]
pub fn capture(case: &Case<'_>, arm: &mut Arm, command: &[&str]) -> Result<Output> {
    ensure!(arm.root == case.run.path().join(&arm.id));
    let home = arm.sandbox.path().join("home");
    let argv = [&["vibe", "--offline"][..], command].concat();
    let output = Command::new(env!("CARGO_BIN_EXE_vibe"))
        .current_dir(arm.consumer())
        .env_clear()
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("VIBE_SETTINGS", &home)
        .env("VIBE_NO_DEFAULT_REGISTRY", "1")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_ALLOW_PROTOCOL", "file")
        .args(&argv[1..])
        .output()?;
    let n = arm.commands.len();
    let stdout = arm.artifact(&format!("stdout-{n}"), &output.stdout)?;
    let stderr = arm.artifact(&format!("stderr-{n}"), &output.stderr)?;
    let exit = output.status.code().context("vibe interrupted")?;
    arm.commands
        .push(json!({"argv":argv,"exit":exit,"stdout":stdout,"stderr":stderr}));
    Ok(output)
}

pub fn grade(case: &Case<'_>, run: &Path) -> Result<Output> {
    Ok(Command::new("python3")
        .arg("-I")
        .arg(case.suite.join("check.py").canonicalize()?)
        .arg(case.id)
        .arg(run)
        .current_dir(run)
        .output()?)
}
