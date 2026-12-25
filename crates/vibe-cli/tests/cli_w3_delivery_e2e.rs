#![deny(unsafe_code)]
use std::{fs, path::Path, process::Command};
use vibe_agents::{
    AttentionState::{self, *},
    delivery::*,
    transfer::{Fragment, KarmanStore},
};

struct Pane {
    state: AttentionState,
    now: u64,
    draft: String,
    wire: Vec<u8>,
}
impl Pane {
    fn new(state: AttentionState) -> Self {
        Self {
            state,
            now: 0,
            draft: String::new(),
            wire: vec![],
        }
    }
    fn send(&mut self, engine: &mut DeliveryEngine, text: &str) -> Receipt {
        engine
            .deliver(
                self,
                &Default::default(),
                Request {
                    id: format!("message-{}", engine.queue.list().len()),
                    text: text.into(),
                    mode: DeliveryMode::SubmitNow,
                    human: true,
                },
            )
            .unwrap()
    }
}
impl Port for Pane {
    fn now(&self) -> u64 {
        self.now
    }
    fn wait(&mut self, ms: u64) {
        self.now += ms
    }
    fn input(&mut self) -> Vec<Vec<u8>> {
        vec![]
    }
    fn structured(&mut self, _: &Request) -> Result<bool, Refusal> {
        Ok(false)
    }
    fn save(&mut self, _: &Receipt) -> Result<(), Refusal> {
        Ok(())
    }
    fn frame(&mut self) -> Result<Frame, Refusal> {
        Ok(Frame {
            state: self.state,
            incarnation: 1,
            generation: 1,
            working_sequence: 0,
            grid_sequence: self.wire.len() as u64,
            screen: String::new(),
            draft: Some(self.draft.clone()),
            quiet_ack: false,
            unseen_approval: false,
        })
    }
    fn write(&mut self, bytes: &[u8]) -> Result<(), Refusal> {
        self.wire.extend(bytes);
        if bytes == b"\r" {
            self.draft.clear()
        } else {
            self.draft = String::from_utf8(
                bytes
                    .strip_prefix(b"\x1b[200~")
                    .unwrap()
                    .strip_suffix(b"\x1b[201~")
                    .unwrap()
                    .to_vec(),
            )
            .unwrap()
        }
        Ok(())
    }
}
#[test]
fn shared_queue_and_exit() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ring.json");
    let mut a = KarmanStore::open_persisted(&path).unwrap();
    let mut b = KarmanStore::open_persisted(&path).unwrap();
    a.capture(Fragment::output("copied", None, Default::default()))
        .unwrap();
    b.reload().unwrap();
    assert_eq!(b.search(None, None, "").next().unwrap().text, "copied");
    let mut e = DeliveryEngine::new("pane", dir.path().into(), "tool");
    let mut p = Pane::new(Asking);
    assert_eq!(p.send(&mut e, "rescue").held, Some(Hold::Asking));
    p.state = Working;
    assert_eq!(p.send(&mut e, "draft").held, Some(Hold::Working));
    p.send(&mut e, "delete");
    e.queue.shift(1, true).unwrap();
    e.queue.edit(0, "edited".into()).unwrap();
    assert_eq!(e.queue.cancel(2).unwrap().text, "delete");
    assert!(e.on_idle(&mut p, &Default::default()).unwrap().is_none());
    assert!(p.wire.is_empty());
    p.state = Idle;
    assert!(
        e.on_idle(&mut p, &Default::default())
            .unwrap()
            .unwrap()
            .submitted_at
            .is_some()
    );
    assert_eq!(p.wire, b"\x1b[200~edited\x1b[201~\r");
    e.rescue(&mut b).unwrap();
    a.reload().unwrap();
    assert_eq!(
        a.search(None, Some("pane"), "").next().unwrap().text,
        "rescue"
    );
    assert_eq!(a.search(None, None, "").count(), 2);
}
fn git(root: &Path, args: &[&str]) -> Vec<u8> {
    let out = Command::new("git")
        .current_dir(root)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
}
#[test]
fn clean_offload_and_turn_end() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    git(root, &["init", "-q"]);
    let mut p = Pane::new(Idle);
    let mut e = DeliveryEngine::new("pane", root.into(), "tool");
    let text = "z".repeat(40 * 1024);
    assert!(p.send(&mut e, &text).submitted_at.is_some());
    let link = std::str::from_utf8(&p.wire)
        .unwrap()
        .strip_prefix("\x1b[200~@")
        .unwrap()
        .strip_suffix("\x1b[201~\r")
        .unwrap();
    assert_eq!(link.lines().count(), 1);
    assert!(link.starts_with(".vibe/tmp/prompts/paste-"));
    let file = root.join(link);
    assert_eq!(fs::read_to_string(&file).unwrap(), text);
    assert!(
        fs::read_to_string(root.join(".git/info/exclude"))
            .unwrap()
            .lines()
            .any(|s| s == "/.vibe/tmp/")
    );
    assert!(git(root, &["status", "--porcelain"]).is_empty());
    e.observe(Working).unwrap();
    e.observe(Asking).unwrap();
    assert!(file.exists());
    e.observe(Idle).unwrap();
    assert!(!file.exists());
    assert!(git(root, &["status", "--porcelain"]).is_empty());
}
#[test]
fn project_provider_settings() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join(".vibe")).unwrap();
    fs::write(
        root.join(".vibe/settings.toml"),
        format!(
            r#"[agents.delivery]
large_text_threshold_bytes=8000
[agents.delivery.settle_ms]
default=450
'{}::tool'=125
"#,
            root.display()
        ),
    )
    .unwrap();
    for (provider, expected) in [("tool", 125), ("other", 450)] {
        let mut e = DeliveryEngine::new("pane", root.join(".vibe/.."), provider);
        e.configure(Some(700), Some(10000), false);
        assert_eq!((e.settle_ms, e.threshold), (expected, 8000));
    }
}
