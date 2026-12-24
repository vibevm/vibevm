#![deny(unsafe_code)]
use super::*;
use crate::AttentionState::*;
use std::{
    fs,
    time::{Duration, SystemTime},
};
struct Stand {
    now: u64,
    f: Frame,
    wire: Vec<Vec<u8>>,
    channel: bool,
    scenario: &'static str,
    dir: tempfile::TempDir,
}
impl Stand {
    fn new(state: AttentionState) -> Self {
        Self {
            now: 0,
            f: Frame {
                state,
                incarnation: 13,
                generation: 2,
                working_sequence: 3,
                grid_sequence: 0,
                screen: String::new(),
                draft: Some(String::new()),
                quiet_ack: false,
                unseen_approval: false,
            },
            wire: vec![],
            channel: false,
            scenario: "echo",
            dir: tempfile::tempdir().unwrap(),
        }
    }
    fn engine(&self) -> DeliveryEngine {
        DeliveryEngine::new("p", self.dir.path().into(), "codex")
    }
    fn enters(&self) -> usize {
        self.wire.iter().filter(|b| b.as_slice() == b"\r").count()
    }
}
impl Port for Stand {
    fn now(&self) -> u64 {
        self.now
    }
    fn frame(&mut self) -> Result<Frame, Refusal> {
        Ok(self.f.clone())
    }
    fn wait(&mut self, ms: u64) {
        self.now += ms;
        if self.scenario == "miss" && self.enters() > 0 {
            self.f.draft = match self.now {
                250 | 750 | 1000 => Some("fix".into()),
                _ => None,
            }
        }
    }
    fn input(&mut self) -> Vec<Vec<u8>> {
        if self.wire.is_empty() {
            return vec![];
        }
        match self.scenario {
            "hover" => vec![b"\x1b[<35;40;12M".to_vec()],
            "key" => vec![vec![b'x']],
            _ => vec![],
        }
    }
    fn structured(&mut self, _: &Request) -> Result<bool, Refusal> {
        Ok(self.channel)
    }
    fn save(&mut self, r: &Receipt) -> Result<(), Refusal> {
        r.persist(&self.dir.path().join("receipt")).unwrap();
        Ok(())
    }
    fn write(&mut self, b: &[u8]) -> Result<(), Refusal> {
        self.wire.push(b.to_vec());
        if b == b"\r" {
            self.f.draft = None;
            if self.scenario == "late" && self.enters() == 1 {
                self.f.screen = "→ [Pasted text #1 +60 lines]".into()
            } else {
                self.f.screen.clear()
            }
            return Ok(());
        }
        if self.scenario == "slow" {
            self.f.draft = None;
            return Ok(());
        }
        if self.scenario == "drop" && self.wire.len() == 1 {
            return Ok(());
        }
        self.f.grid_sequence += 1;
        match self.scenario {
            "dialog" => self.f.screen = "› 1. Trust and run them".into(),
            "chip" => self.f.screen = "→ [Pasted text #1 +60 lines]".into(),
            "late" => self.f.quiet_ack = true,
            _ => self.f.draft = Some(String::from_utf8(b[6..b.len() - 6].to_vec()).unwrap()),
        }
        Ok(())
    }
}
fn req(text: &str) -> Request {
    Request {
        id: text.len().to_string(),
        text: text.into(),
        mode: DeliveryMode::SubmitNow,
        human: false,
    }
}
#[test]
fn states_and_rescue() {
    let stops = Default::default();
    for (state, h) in [
        (Working, Hold::Working),
        (Unknown, Hold::Unknown),
        (Asking, Hold::Asking),
    ] {
        let mut p = Stand::new(state);
        let mut e = p.engine();
        let r = e.deliver(&mut p, &stops, req("a")).unwrap();
        assert_eq!(r.held, Some(h));
        assert!(!r.prompt_human);
        let mut b = req("bb");
        b.human = true;
        let r = e.deliver(&mut p, &stops, b).unwrap();
        assert_eq!(r.prompt_human, state == Unknown);
        assert!(p.wire.is_empty());
        e.queue.edit(1, "edited".into()).unwrap();
        e.queue.shift(1, true).unwrap();
        assert_eq!(e.queue.list()[0].text, "edited");
        p.f.state = Idle;
        e.on_idle(&mut p, &stops).unwrap();
        assert_eq!(p.wire[0], b"\x1b[200~edited\x1b[201~");
        let (left, _) = e.queue.exit(true).unwrap();
        assert_eq!(left[0].text, "a");
    }
    let mut p = Stand::new(Idle);
    let mut e = p.engine();
    let mut a = req("fix");
    a.mode = DeliveryMode::default();
    e.deliver(&mut p, &stops, a).unwrap();
    assert_eq!(p.enters(), 0);
    p.channel = true;
    e.deliver(&mut p, &stops, req("api")).unwrap();
    assert_eq!(p.wire.len(), 1);
}
#[test]
fn render_and_competition() {
    for (scenario, enter) in [
        ("slow", 0),
        ("key", 0),
        ("dialog", 0),
        ("hover", 1),
        ("drop", 1),
        ("miss", 2),
    ] {
        let mut p = Stand::new(Idle);
        p.scenario = scenario;
        let r = p
            .engine()
            .deliver(&mut p, &Default::default(), req("fix"))
            .unwrap();
        assert_eq!(p.enters(), enter, "{scenario}");
        assert_eq!(r.repasted, scenario == "drop");
        assert_eq!(r.withheld_for.is_some(), enter == 0);
        if scenario == "miss" {
            assert_eq!(p.now, 1500)
        }
        if scenario == "slow" {
            assert_eq!(p.now, 1500);
            let saved: serde_json::Value =
                serde_json::from_slice(&fs::read(p.dir.path().join("receipt")).unwrap()).unwrap();
            assert_eq!(saved["withheldFor"], "unconfirmed");
            assert!(!p.wire.concat().contains(&13));
        }
    }
}
#[test]
fn cursor() {
    use gate::*;
    assert!(!collapses(&"x".repeat(800)));
    assert!(collapses(&"x".repeat(801)));
    assert!(collapses(&format!("\t{}", "x".repeat(799))));
    assert!(!collapses(&"\r\n".repeat(800)));
    assert!(collapses(&"\r\n".repeat(801)));
    let text = "long line of prompt\n".repeat(60);
    let row = "  → [Pasted text #1 +60 lines]";
    assert!(chip(row, &text));
    assert!(!chip(row, &"a\n".repeat(40)));
    for tail in [" more", " [Pasted text #2 +60 lines]", "\n→ newer"] {
        assert!(!chip(&format!("{row}{tail}"), &text))
    }
    for (scenario, n) in [("late", 2), ("chip", 1)] {
        let mut p = Stand::new(Idle);
        p.scenario = scenario;
        let mut e = DeliveryEngine::new("p", p.dir.path().into(), "cursor");
        e.deliver(&mut p, &Default::default(), req(&text)).unwrap();
        assert_eq!(p.enters(), n);
        assert!(p.now <= 3000);
    }
}
#[test]
fn bulk() {
    let mut p = Stand::new(Idle);
    let mut e = p.engine();
    fs::create_dir(p.dir.path().join(".git")).unwrap();
    let text = "a".repeat(40960);
    let r = e.deliver(&mut p, &Default::default(), req(&text)).unwrap();
    let root = p.dir.path();
    let b = &p.wire[0];
    assert!(b.len() < 300);
    let link = std::str::from_utf8(&b[7..b.len() - 6]).unwrap();
    assert!(link.starts_with(".vibe/tmp/prompts/paste-"));
    let file = root.join(link);
    assert_eq!(fs::read_to_string(&file).unwrap(), text);
    assert!(
        fs::read_to_string(root.join(".git/info/exclude"))
            .unwrap()
            .contains("/.vibe/tmp/")
    );
    assert!(!root.join(".gitignore").exists());
    e.turn_end(&r.request_id).unwrap();
    assert!(!file.exists());
    offload::stage(root, 2, "old").unwrap();
    assert_eq!(
        offload::sweep(root, SystemTime::now() + Duration::from_secs(8 * 86400)).unwrap(),
        1
    );
}

#[test]
fn automatic_cleanup_and_orphans() {
    let mut p = Stand::new(Idle);
    let mut e = p.engine();
    let root = p.dir.path().to_owned();
    fs::create_dir(root.join(".git")).unwrap();
    let dir = root.join(".vibe/tmp/prompts");
    for finish in [Idle, Failed, Exited, Review] {
        e.deliver(&mut p, &Default::default(), req(&"a".repeat(40960)))
            .unwrap();
        assert!(!e.observe(Idle).unwrap());
        e.observe(Working).unwrap();
        e.observe(Unknown).unwrap();
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        assert!(e.observe(finish).unwrap());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
    }
    offload::stage(&root, 3, "orphan").unwrap();
    fs::write(dir.join("notes.txt"), "keep").unwrap();
    assert_eq!(offload::sweep(&root, SystemTime::now()).unwrap(), 0);
    assert_eq!(
        offload::sweep(&root, SystemTime::now() + Duration::from_secs(8 * 86400)).unwrap(),
        1
    );
    assert!(dir.join("notes.txt").exists());
}
#[test]
fn rescue_is_visible_to_a_second_handle() {
    use crate::transfer::KarmanStore;
    let mut p = Stand::new(Working);
    let mut e = p.engine();
    let path = p.dir.path().join("ring.json");
    let mut reader = KarmanStore::open_persisted(&path).unwrap();
    let mut writer = KarmanStore::open_persisted(&path).unwrap();
    e.deliver(&mut p, &Default::default(), req("queued"))
        .unwrap();
    e.rescue(&mut writer).unwrap();
    reader.reload().unwrap();
    assert_eq!(
        reader.search(None, Some("p"), "").next().unwrap().text,
        "queued"
    );
    assert!(e.queue.list().is_empty());
}
