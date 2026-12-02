#![allow(dead_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#PIN-COMMAND");

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Output,
};
use vibe_test_support::UserScratch;

pub const ID: &str = "chg-0123456789abcdef0123456789abcdef";
pub const ADDR: &str = "spec://org.fixture/alpha/common/SESSION";
const CHANGE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../formats/corpora/change-manifest/e1/valid/representative.toml"
));
pub const REMEMBER_ME: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<spec xmlns=\"https://vibevm.org/spec/1\">\n  <REMEMBER-ME title=\"Remember me\" kind=\"req\" key=\"Remember me\">\n    <p>The system SHALL keep a remembered session for 30 days.</p>\n  </REMEMBER-ME>\n</spec>\n";

pub struct Overlay {
    pub user: UserScratch,
    pub root: tempfile::TempDir,
}

impl Overlay {
    pub fn new(delta: &str, payloads: &[(&str, &str)]) -> Self {
        let o = Self {
            user: UserScratch::new(),
            root: tempfile::tempdir().unwrap(),
        };
        fs::write(
            o.root.path().join("vibe.toml"),
            "[project]\ngroup='org.fixture'\nname='alpha'\nversion='1.0.0'\n",
        )
        .unwrap();
        let session = o.session_path();
        fs::create_dir_all(session.parent().unwrap()).unwrap();
        fs::write(session, SESSION).unwrap();
        let dir = o.change_dir();
        fs::create_dir_all(&dir).unwrap();
        for (name, text) in [
            ("change.toml", CHANGE),
            ("intent.md", "# Intent\n@fact:INTENT Shared intent.\n"),
            (
                "acceptance.md",
                "# Acceptance\n@fact:ACCEPT Local criterion.\n",
            ),
            ("delta.toml", delta),
        ] {
            fs::write(dir.join(name), text).unwrap();
        }
        for (name, text) in payloads {
            let path = dir.join("payload").join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        o
    }

    fn specs(&self) -> PathBuf {
        self.root
            .path()
            .join(vibe_core::layout::current_specs_root())
    }
    pub fn change_dir(&self) -> PathBuf {
        self.specs().join("changes").join(ID)
    }
    pub fn session_path(&self) -> PathBuf {
        self.specs().join("common/SESSION.xml")
    }
    pub fn read(&self, path: &Path) -> String {
        fs::read_to_string(path).unwrap()
    }
    pub fn vibe(&self, args: &[&str]) -> Output {
        self.user
            .vibe()
            .args(args)
            .arg("--path")
            .arg(self.root.path())
            .output()
            .unwrap()
    }
    pub fn digest(&self, id: &str) -> String {
        let doc = vibe_specdoc::from_xml(&self.read(&self.session_path())).unwrap();
        let mut pending: Vec<_> = doc.sections.iter().collect();
        while let Some(section) = pending.pop() {
            if section.id.as_deref() == Some(id) {
                return vibe_specdoc::unit_digest(section);
            }
            pending.extend(&section.sections);
        }
        panic!("missing fixture section {id}");
    }
    pub fn snapshot(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut files = BTreeMap::new();
        let root = self.root.path();
        let mut pending = vec![root.to_path_buf()];
        while let Some(dir) = pending.pop() {
            for entry in fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    pending.push(path);
                } else {
                    files.insert(
                        path.strip_prefix(root).unwrap().to_owned(),
                        fs::read(path).unwrap(),
                    );
                }
            }
        }
        files
    }
}

pub const SESSION: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<spec xmlns="https://vibevm.org/spec/1">
  <title>Session</title>
  <REQUIREMENTS title="Requirements">
    <IDLE-TIMEOUT title="Idle timeout" kind="req" key="Idle timeout">
      <p>The system SHALL end a session after 30 minutes without activity.</p>
      <ACTIVE-SESSION-IS-KEPT title="Active session is kept" kind="scenario" key="Active session is kept">
        <p>WHEN a request arrives within 30 minutes THEN the session stays open.</p>
      </ACTIVE-SESSION-IS-KEPT>
      <SESSION-ENDS-WHEN-IDLE title="Session ends when idle" kind="scenario" key="Session ends when idle">
        <p>WHEN no request arrives for 30 minutes THEN the session ends.</p>
      </SESSION-ENDS-WHEN-IDLE>
    </IDLE-TIMEOUT>
    <LEGACY-GRACE title="Legacy grace" kind="req" key="Legacy grace">
      <p>The system SHALL keep a grace period of 5 minutes.</p>
    </LEGACY-GRACE>
    <LOGOUT title="Logout" kind="req" key="Logout">
      <p>The system SHALL end a session on request.</p>
    </LOGOUT>
  </REQUIREMENTS>
</spec>
"#;

pub const REPLACE_15: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<spec xmlns="https://vibevm.org/spec/1">
  <IDLE-TIMEOUT title="Idle timeout" kind="req" key="Idle timeout">
    <p>The system SHALL end a session after 15 minutes without activity.</p>
    <ACTIVE-SESSION-IS-KEPT title="Active session is kept" kind="scenario" key="Active session is kept">
      <p>WHEN a request arrives within 15 minutes THEN the session stays open.</p>
    </ACTIVE-SESSION-IS-KEPT>
    <SESSION-ENDS-WHEN-IDLE title="Session ends when idle" kind="scenario" key="Session ends when idle">
      <p>WHEN no request arrives for 15 minutes THEN the session ends.</p>
    </SESSION-ENDS-WHEN-IDLE>
  </IDLE-TIMEOUT>
</spec>
"#;
