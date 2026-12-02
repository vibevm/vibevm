#![allow(dead_code)]

use crate::common::UserScratch;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Output,
};
use tempfile::TempDir;
use vibe_core::layout::current_specs_root;

pub const ADDRESS: &str = "spec://org.example/payments/FEAT-004#DELIVERY";
pub const ID: &str = "eu-payouts";

pub struct ChangeWorld {
    pub user: UserScratch,
    pub project: TempDir,
    pub registry: TempDir,
}

impl ChangeWorld {
    pub fn installed() -> Self {
        let world = Self {
            user: UserScratch::new(),
            project: tempfile::tempdir().unwrap(),
            registry: tempfile::tempdir().unwrap(),
        };
        for v in ["1.0.0", "1.1.0"] {
            let package = world
                .registry
                .path()
                .join("org.example/payments")
                .join(format!("v{v}"));
            let specs = package.join(current_specs_root());
            fs::create_dir_all(&specs).unwrap();
            fs::write(
                package.join("vibe.toml"),
                format!(
                    "[package]\ngroup='org.example'\nname='payments'\nkind='feat'\nversion='{v}'\n"
                ),
            )
            .unwrap();
            fs::write(
                specs.join("FEAT-004.md"),
                format!("# Payments\n\n@fact:DELIVERY Payouts version {v}. @status:spec/done\n\n@fact:RETRY Retry a payout. @status:spec/done\n"),
            )
            .unwrap();
        }
        fs::write(
            world.project.path().join("vibe.toml"),
            "[project]\ngroup='org.consumer'\nname='demo'\nversion='1.0.0'\n",
        )
        .unwrap();
        world.install("1.0.0");
        world
    }

    pub fn install(&self, version: &str) {
        self.install_package("payments", version);
    }
    #[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-SCAFFOLD")]
    pub fn install_package(&self, name: &str, version: &str) {
        let out = self
            .user
            .vibe()
            .args([
                "install",
                &format!("org.example/{name}@={version}"),
                "--path",
            ])
            .arg(self.project.path())
            .arg("--registry")
            .arg(self.registry.path())
            .arg("--assume-yes")
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    pub fn upgrade(&self) {
        self.install("1.1.0");
    }
    pub fn vibe(&self, args: &[&str]) -> Output {
        self.user
            .vibe()
            .current_dir(self.project.path())
            .args(args)
            .output()
            .unwrap()
    }
    pub fn new_change(&self) {
        let out = self.vibe(&[
            "change",
            "new",
            "--from",
            ADDRESS,
            "--title",
            "EU payouts",
            "--id",
            ID,
        ]);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    pub fn change_dir(&self, id: &str) -> PathBuf {
        self.project
            .path()
            .join(current_specs_root())
            .join("changes")
            .join(id)
    }
    pub fn slot_sha(&self, version: &str, tail: &str) -> String {
        let path = self.project.path().join(crate::common::slot_rel(
            "org.example.payments",
            version,
            tail,
        ));
        format!(
            "sha256:{}",
            vibe_workspace::vibedeps::sha256_file(&path).unwrap()
        )
    }
    pub fn snapshot(&self, id: &str) -> BTreeMap<PathBuf, Vec<u8>> {
        fn walk(root: &Path, at: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
            for entry in fs::read_dir(at).unwrap() {
                let entry = entry.unwrap();
                let path = entry.path();
                if entry.file_type().unwrap().is_dir() {
                    walk(root, &path, out);
                } else {
                    out.insert(
                        path.strip_prefix(root).unwrap().to_owned(),
                        fs::read(path).unwrap(),
                    );
                }
            }
        }
        let root = self.change_dir(id);
        let mut out = BTreeMap::new();
        walk(&root, &root, &mut out);
        out
    }
}
