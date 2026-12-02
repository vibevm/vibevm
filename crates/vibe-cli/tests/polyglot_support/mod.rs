//! The shared fixture of the polyglot acceptance trials (DESIGN section 16):
//! a local registry directory, packages published into it file by file, a
//! project that installs them offline, and the `vibe` runs a trial reads.

#![allow(dead_code)]

use std::fs;
use std::path::Path;
use std::process::Output;

use vibe_test_support::UserScratch;

/// The capability spec `session` of the opening example of PROP-082 (21 lines).
pub const SESSION: &str = concat!(
    "# Session\n",
    "\n",
    "## Purpose\n",
    "\n",
    "Sessions keep a user signed in between requests and end when the user is away.\n",
    "\n",
    "## Requirements\n",
    "\n",
    "### Requirement: Idle timeout\n",
    "\n",
    "The system SHALL end a session after 15 minutes without activity.\n",
    "\n",
    "#### Scenario: Active session is kept\n",
    "\n",
    "- **WHEN** a request arrives within 15 minutes\n",
    "- **THEN** the session stays open\n",
    "\n",
    "#### Scenario: Session ends when idle\n",
    "\n",
    "- **WHEN** no request arrives for 15 minutes\n",
    "- **THEN** the session is closed\n",
);

/// Writes `path` below `root` with its parent directories.
pub fn write(root: &Path, path: &str, text: &str) {
    let file = root.join(path);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, text).unwrap();
}

/// One dialect source row of the table `project` or `package`.
pub fn dialect_row(
    table: &str,
    directory: &str,
    dialect: &str,
    edition: &str,
    mount: &str,
) -> String {
    format!(
        "\n[[{table}.sources]]\ndirectory = \"{directory}\"\nmedia = \"text/markdown\"\ninterpretation = \"dialect\"\nrole = \"spec\"\nloading = \"scan\"\ndialect = \"{dialect}\"\nedition = \"{edition}\"\nmount = \"{mount}\"\n"
    )
}

/// The manifest of the package `org.acme/<name>` with these source rows.
pub fn package_manifest(name: &str, version: &str, rows: &str) -> String {
    format!(
        "[package]\ngroup = \"org.acme\"\nname = \"{name}\"\nversion = \"{version}\"\nkind = \"feat\"\n{rows}"
    )
}

/// A scratch user home, a local registry directory and a project directory.
pub struct Trial {
    pub user: UserScratch,
    pub registry: tempfile::TempDir,
    pub project: tempfile::TempDir,
}

impl Trial {
    pub fn start() -> Trial {
        let user = UserScratch::new();
        fs::write(user.settings.join("registry.toml"), "").unwrap();
        Trial {
            user,
            registry: tempfile::tempdir().unwrap(),
            project: tempfile::tempdir().unwrap(),
        }
    }

    /// Publishes `org.acme/<name>@<version>`: each file below `<registry>/org.acme/<name>/v<version>/`.
    pub fn publish(&self, name: &str, version: &str, files: &[(&str, &str)]) {
        let package = self
            .registry
            .path()
            .join("org.acme")
            .join(name)
            .join(format!("v{version}"));
        for (path, text) in files {
            write(&package, path, text);
        }
    }

    /// Writes the project `org.acme/<name>`: its manifest (XML materialisation,
    /// the source rows, the required packages, the local registry) and its files.
    pub fn project(
        &self,
        name: &str,
        rows: &str,
        requires: &[(&str, &str)],
        files: &[(&str, &str)],
    ) {
        let mut manifest = format!(
            "[project]\ngroup = \"org.acme\"\nname = \"{name}\"\nversion = \"1.0.0\"\nspec_format = \"xml\"\n{rows}\n[requires.packages]\n"
        );
        for (package, version) in requires {
            manifest.push_str(&format!("\"{package}\" = \"{version}\"\n"));
        }
        manifest.push_str(&format!(
            "\n[[registry]]\nname = \"local\"\nurl = \"file://{}\"\n",
            self.registry.path().display()
        ));
        write(self.project.path(), "vibe.toml", &manifest);
        for (path, text) in files {
            write(self.project.path(), path, text);
        }
    }

    /// `vibe <args> --path <project>` under the scratch home.
    pub fn run(&self, args: &[&str]) -> Output {
        self.user
            .vibe()
            .env("HOME", &self.user.settings)
            .env("USERPROFILE", &self.user.settings)
            .env_remove("VIBE_AGENT_COMMAND")
            .env_remove("VIBE_AGENT_ARGS")
            .args(args)
            .arg("--path")
            .arg(self.project.path())
            .output()
            .unwrap()
    }

    /// `vibe install --offline` of the required packages, or of `packages`; it must succeed.
    pub fn install(&self, packages: &[&str]) {
        let mut args = vec![
            "install",
            "--offline",
            "--assume-yes",
            "--no-default-registry",
        ];
        args.extend_from_slice(packages);
        let output = self.run(&args);
        assert!(
            output.status.success(),
            "install: stdout={} stderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }

    /// The one JSON document a successful `vibe --json <args>` prints.
    pub fn json(&self, args: &[&str]) -> serde_json::Value {
        let mut full = vec!["--json"];
        full.extend_from_slice(args);
        let output = self.run(&full);
        assert!(
            output.status.success(),
            "{args:?}: stdout={} stderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        serde_json::from_slice(&output.stdout).unwrap()
    }

    /// The unit `address` of `vibe --json units`, with every member.
    pub fn unit(&self, address: &str) -> serde_json::Value {
        let report = self.json(&["units"]);
        report["units"]
            .as_array()
            .unwrap()
            .iter()
            .find(|unit| unit["address"] == address)
            .unwrap_or_else(|| panic!("no unit {address} in {report}"))
            .clone()
    }

    /// The units of `vibe --json units <args>`, each without `digest` (checked to be
    /// `sha256:` and 64 more characters) and without `relations`.
    pub fn units(&self, args: &[&str]) -> Vec<serde_json::Value> {
        let mut full = vec!["units"];
        full.extend_from_slice(args);
        let report = self.json(&full);
        report["units"]
            .as_array()
            .unwrap()
            .iter()
            .map(|unit| {
                let digest = unit["digest"].as_str().unwrap();
                assert!(
                    digest.starts_with("sha256:") && digest.len() == 71,
                    "{digest}"
                );
                let mut unit = unit.clone();
                let members = unit.as_object_mut().unwrap();
                members.remove("digest");
                members.remove("relations");
                unit
            })
            .collect()
    }
}
