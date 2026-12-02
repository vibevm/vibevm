use std::{fs, path::PathBuf, process::Output};
use tempfile::TempDir;
use vibe_test_support::UserScratch;

pub const V1: &[(&str, &[u8])] = &[
    ("templates/a.txt", b"alpha\n"),
    ("templates/b.txt", b"beta\n"),
    ("templates/img.bin", &[0, 159, 146, 150]),
];

pub struct Fixture {
    pub user: UserScratch,
    pub project: TempDir,
    pub registry: TempDir,
}
impl Fixture {
    pub fn installed() -> Self {
        let f = Self {
            user: UserScratch::new(),
            project: tempfile::tempdir().unwrap(),
            registry: tempfile::tempdir().unwrap(),
        };
        f.publish("1.0.0", V1);
        fs::write(f.user.settings.join("registry.toml"), "").unwrap();
        fs::write(f.file("vibe.toml"), format!("[project]\nname='derive'\nversion='1.0.0'\n[requires.packages]\n'org.fixture/style'='*'\n[[registry]]\nname='fixture'\nurl='file://{}'\n", f.registry.path().display())).unwrap();
        f.install(&[]);
        f
    }
    pub fn publish(&self, version: &str, files: &[(&str, &[u8])]) {
        let root = self
            .registry
            .path()
            .join("org.fixture/style")
            .join(format!("v{version}"));
        fs::create_dir_all(&root).unwrap();
        fs::write(
            root.join("vibe.toml"),
            format!(
                "[package]\ngroup='org.fixture'\nname='style'\nversion='{version}'\nkind='tool'\n"
            ),
        )
        .unwrap();
        for (rel, bytes) in files {
            let path = root.join(rel);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }
    }
    fn install(&self, packages: &[&str]) {
        let mut args = vec!["install", "--json", "--assume-yes", "--no-default-registry"];
        args.extend_from_slice(packages);
        let out = self.vibe(&args);
        assert!(
            out.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }
    pub fn upgrade_to(&self, version: &str) {
        self.install(&[&format!("org.fixture/style@={version}")]);
    }
    pub fn vibe(&self, args: &[&str]) -> Output {
        self.user
            .vibe()
            .current_dir(self.project.path())
            .env("HOME", &self.user.settings)
            .args(args)
            .arg("--path")
            .arg(self.project.path())
            .output()
            .unwrap()
    }
    pub fn json(&self, args: &[&str]) -> serde_json::Value {
        let mut args = args.to_vec();
        args.push("--json");
        let out = self.vibe(&args);
        assert!(
            out.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).unwrap()
    }
    pub fn fail(&self, args: &[&str]) -> Output {
        let out = self.vibe(args);
        assert!(!out.status.success(), "{args:?} unexpectedly succeeded");
        out
    }
    pub fn file(&self, rel: &str) -> PathBuf {
        self.project.path().join(rel)
    }
    pub fn records(&self) -> toml::Value {
        toml::from_str(&fs::read_to_string(self.file("vibe-derive.toml")).unwrap()).unwrap()
    }
}
