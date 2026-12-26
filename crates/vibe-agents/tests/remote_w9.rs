#![deny(unsafe_code)]
use base64::{Engine, engine::general_purpose::STANDARD};
use sha2::{Digest, Sha256};
use vibe_agents::remote::{
    Caller::*, Refusal::*, hosts::*, pairing::*, relay::*, ssh::*, ssh_keys::*, wsl_vm::*, *,
};
fn online(c: &mut Catalog, h: &str) -> Attempt {
    let a = c.begin(h).unwrap();
    c.finish(&a, "1", "1", false).unwrap();
    a
}
#[test]
fn generation_epoch_and_silence() {
    let mut c = Catalog::default();
    let old = c.begin("h").unwrap();
    let a = online(&mut c, "h");
    assert_eq!(c.finish(&old, "1", "1", true), Err(Superseded));
    c.lost(&a, 872).unwrap();
    assert_eq!(
        c.unreachable("h", false),
        Some(("h — unreachable since 14:32".into(), "last known"))
    );
    assert_eq!(
        c.unreachable("h", true),
        Some(("h — нет связи с 14:32".into(), "последнее известное"))
    );
    let b = c.begin("h").unwrap();
    c.replace_provider().unwrap();
    assert_eq!(c.finish(&b, "1", "1", false), Err(Superseded));
    let a = c.begin("h").unwrap();
    assert_eq!(c.finish(&a, "1", "1", true), Err(Locked));
    assert_eq!(c.begin("h"), Err(Locked));
    assert_eq!(c.health("h").word(true), "заблокирован");
}
#[test]
fn migration_and_bootstrap() {
    let mut c = Catalog::default();
    let a = online(&mut c, "a");
    let b = online(&mut c, "b");
    let data = br#"{"source":"a","target":"b","workspace":"x"}"#;
    let hash = Sha256::digest(data).into();
    assert!(
        c.migration(Person, &a, &b, Preflight::Drained, data, hash)
            .is_ok()
    );
    assert_eq!(
        c.migration(Person, &a, &b, Preflight::Drained, data, [0; 32])
            .unwrap_err(),
        DigestMismatch
    );
    assert_eq!(
        c.migration(Person, &a, &b, Preflight::Leases, data, hash)
            .unwrap_err(),
        Occupied
    );
    assert_eq!(
        bootstrap(Person, 2, Some(1), data, hash),
        Ok(Bootstrap::Upgrade)
    );
    assert_eq!(bootstrap(Agent, 2, None, data, hash), Err(Denied));
}
#[test]
fn transport_flags() {
    let client = Client {
        state: std::env::temp_dir(),
        platform: Platform::Linux,
        reuse: None,
        targets: [(
            "id".into(),
            Target {
                destination: "test".into(),
                unclaimed_hostname: Some("fe80::1%net".into()),
                identity_file: Some("none".into()),
                jump: None,
                port: Some(2222),
            },
        )]
        .into(),
    };
    for mode in [
        Mode::Managed,
        Mode::Sftp,
        Mode::Forward {
            local: 1234,
            remote: 1235,
        },
        Mode::Plain { rows: 24, cols: 80 },
    ] {
        let plain = matches!(mode, Mode::Plain { .. });
        let plan = client.plan("id", Person, mode, "id".into()).unwrap();
        let args = plan.args;
        assert_eq!(&args[args.len() - 2..], ["--", "test"]);
        for opt in [
            "UpdateHostKeys=no",
            "IdentityFile=none",
            "Hostname=fe80::1%%net",
        ] {
            assert!(args.windows(2).any(|p| p == ["-o", opt]))
        }
        assert_eq!(args.contains(&"ForwardAgent=no".into()), !plain);
        if plain {
            assert!(!args.iter().any(|a| a.starts_with("Control")))
        } else {
            assert!(args.contains(&"StrictHostKeyChecking=yes".into()))
        }
    }
    assert!(
        client
            .plan("id", Agent, Mode::Plain { rows: 1, cols: 1 }, "id".into())
            .is_err()
    );
    assert_eq!(Platform::Windows.reuse(Some(true)), None);
}
#[test]
fn prompts_and_backoff() {
    assert_eq!(
        classify("Host key verification password?", false),
        Prompt::Refuse
    );
    assert_eq!(
        classify("Confirm user presence", true),
        Prompt::Touch("Коснитесь ключа безопасности")
    );
    assert_eq!(classify("OTP:", true), Prompt::MaskedCode);
    assert_eq!(classify("PIN:", false), Prompt::MaskedPin);
    assert_eq!(classify("Password:", false), Prompt::MaskedPassword);
    let mut r = Reconnect::default();
    r.dropped();
    assert_eq!(std::iter::from_fn(|| r.delay_secs()).count(), 5);
    assert_eq!(r.wake(), Some(0));
    r.stop();
    r.dropped();
    assert_eq!(r.wake(), None);
    assert_eq!(r.delay_secs(), None);
}
fn blob(n: u8) -> String {
    let mut b = b"\x00\x00\x00\x0bssh-ed25519\x00\x00\x00\x20".to_vec();
    b.extend([n; 32]);
    STANDARD.encode(b)
}
fn key(n: u8) -> Key {
    Key::parse("ssh-ed25519", &blob(n)).unwrap()
}
#[test]
fn trust_precedence() {
    let row = format!("*.test ssh-ed25519 {}", blob(1));
    let h = "a.test";
    assert_eq!(inspect(h, &key(1), &row, true), Ok(Trust::Trusted));
    assert_eq!(inspect(h, &key(2), &row, false), Err(ChangedKey));
    assert_eq!(inspect(h, &key(2), "", true), Err(Strict));
    assert_eq!(
        inspect(h, &key(1), &format!("{row}\n@revoked {row}"), false),
        Err(Revoked)
    );
    assert_eq!(
        inspect(h, &key(1), &format!("@cert-authority {row}"), false),
        Err(UnknownKeyType)
    );
    assert_eq!(
        inspect(h, &key(1), "a.test ssh-rsa AAAA", false),
        Err(UnknownKeyType)
    );
}
#[test]
fn serialized_accept_and_person_forget() {
    let tmp = tempfile::tempdir().unwrap();
    let store = KeyStore::new(tmp.path().into()).unwrap();
    let mut c = Catalog::default();
    let old = c.begin("a").unwrap();
    let a = c.begin("a").unwrap();
    let b = c.begin("b").unwrap();
    assert_eq!(
        store.accept(&c, &old, Person, &key(1), "", false),
        Err(Superseded)
    );
    assert_eq!(store.accept(&c, &a, Agent, &key(1), "", false), Err(Denied));
    std::thread::scope(|s| {
        for attempt in [&a, &b] {
            let (c, store) = (&c, &store);
            s.spawn(move || {
                store
                    .accept(c, attempt, Person, &key(1), "", false)
                    .unwrap()
            });
        }
    });
    let read = || std::fs::read_to_string(tmp.path().join("known_hosts")).unwrap();
    assert_eq!(read().lines().count(), 2);
    assert_eq!(store.forget(Agent, "a"), Err(Denied));
    store.forget(Person, "a").unwrap();
    assert_eq!(read(), format!("b ssh-ed25519 {}\n", blob(1)));
}
#[test]
fn non_waking_discovery() {
    let mut d = Discovery::default();
    let dir = std::env::temp_dir();
    assert!(d.probe(true, None, false, dir.clone()).is_err());
    assert_eq!(
        d.probe(true, Some(true), true, dir).unwrap().args,
        ["--list", "--quiet", "--running"]
    );
    let bytes = "docker-desktop\r\nDebian\r\nЛинукс\r\n"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect::<Vec<_>>();
    assert_eq!(
        distributions(&bytes, Some("Линукс")).unwrap(),
        ["Линукс", "Debian"]
    );
    assert_eq!(admit("a", "a", Running::Stopped, None), Err(Offline));
    assert_eq!(admit("a", "b", Running::Yes, None), Err(Superseded));
    assert_eq!(
        admit("a", "a", Running::Unknown, Some(Person)),
        Err(Unverified)
    );
    let p = unc("Debian", "/home/me").unwrap();
    assert_eq!(linux("Debian", &p).unwrap(), "/home/me");
    assert!(unc("Debian", "/a/../b").is_err());
    assert!(linux("other", &p).is_err());
}
#[test]
fn vm_pin_survives_sleep() {
    let dir = tempfile::tempdir().unwrap();
    let store = KeyStore::new(dir.path().into()).unwrap();
    let mut vm = Vm::default();
    let mut c = Catalog::default();
    let a = c.begin("vm").unwrap();
    vm.start(Person).unwrap();
    vm.provision(&c, &a, &store, key(1), "").unwrap();
    c.finish(&a, "1", "1", false).unwrap();
    vm.verified(&c, &a, &key(1)).unwrap();
    vm.suspend(Person).unwrap();
    assert_eq!(vm.state(), State::Sleeping);
    vm.start(Person).unwrap();
    assert_eq!(vm.provision(&c, &a, &store, key(2), ""), Err(ChangedKey));
    assert_eq!(vm.state(), State::Error);
}
#[test]
fn pairing_is_single_use_and_expires() {
    let mut d = Devices::new("h".into(), [1; 32]);
    assert!(d.issue(Agent, true, Person, Default::default(), 0).is_err());
    let code = d
        .issue(Person, true, Person, Default::default(), 1)
        .unwrap();
    assert!(matches!(
        d.exchange(code.qr_payload(), [2; 32], 601),
        Err(Expired)
    ));
    let code = d
        .issue(Person, true, Person, Default::default(), 2)
        .unwrap();
    assert!(d.exchange(&"A".repeat(86), [2; 32], 3).is_err());
    assert!(d.exchange(code.qr_payload(), [2; 32], 3).is_ok());
    assert!(d.exchange(code.qr_payload(), [2; 32], 3).is_err());
}
#[test]
fn federated_browser_revocation() {
    let mut c = Catalog::default();
    let a = online(&mut c, "h");
    let b = online(&mut c, "b");
    let mut d = Devices::new("h".into(), [1; 32]);
    let code = d
        .issue(
            Person,
            true,
            Person,
            [Capability::Browser, Capability::Dispatch].into(),
            1,
        )
        .unwrap();
    let g = d.exchange(code.qr_payload(), [2; 32], 2).unwrap();
    assert_eq!(
        d.route(&c, &b, &g, Agent, Capability::Dispatch),
        Err(Denied)
    );
    assert_eq!(d.route(&c, &a, &g, Agent, Capability::Dispatch), Ok(Agent));
    assert_eq!(d.route(&c, &a, &g, Agent, Capability::Browser), Err(Denied));
    let t = BrowserTunnel::plan(&d, &c, &a, &g, 1234, 1235).unwrap();
    let (l, r) = t.endpoints();
    assert!(l.ip().is_loopback() && r.ip().is_loopback());
    let origin = format!("http://{l}");
    assert!(t.authorize(&d, &c, &g, &origin, t.token()).is_ok());
    assert!(
        t.authorize(&d, &c, &g, "http://localhost", t.token())
            .is_err()
    );
    assert!(t.authorize(&d, &c, &g, &origin, &[0; 32]).is_err());
    d.revoke(Person, [2; 32]).unwrap();
    assert_eq!(t.authorize(&d, &c, &g, &origin, t.token()), Err(Revoked));
}
// Scripted endpoint fixture accepts exactly one dummy sealed payload.
struct Fixture;
impl Exchange for Fixture {
    type Channel = Self;
    fn establish(
        self,
        pin: [u8; 32],
        relay: [u8; 32],
        _: [u8; 32],
        proof: &[u8],
    ) -> Result<([u8; 32], Self), Refusal> {
        if pin != [1; 32] || relay != [2; 32] || proof != b"fixture" {
            return Err(Unverified);
        }
        Ok(([3; 32], self))
    }
}
impl Cipher for Fixture {
    fn seal(&mut self, _: &[u8], plain: &[u8]) -> Result<Vec<u8>, Refusal> {
        assert_eq!(plain, b"x");
        Ok(vec![7; 17])
    }
    fn open(&mut self, _: &[u8], sealed: &[u8]) -> Result<Vec<u8>, Refusal> {
        if sealed != [7; 17] {
            return Err(Unverified);
        }
        Ok(vec![b'x'])
    }
}
#[test]
fn bounded_opaque_relay() {
    let handshake = || Handshake::begin([1; 32], [2; 32], 1).unwrap();
    assert!(
        handshake()
            .finish(Fixture, b"fixture", 16, Direction::ToHost)
            .is_err()
    );
    assert!(
        handshake()
            .finish(Fixture, b"bad", 2, Direction::ToHost)
            .is_err()
    );
    let session = |dir| handshake().finish(Fixture, b"fixture", 2, dir).unwrap();
    let mut tx = session(Direction::ToHost);
    let mut rx = session(Direction::ToClient);
    let mut frame = tx.encode(Kind::Binary, b"x").unwrap();
    let ticket = Ticket::issue(1).unwrap();
    let token = *ticket.token();
    let mut splice = ticket.connect(&token, 2).unwrap();
    assert_eq!(
        rx.decode(Kind::Binary, splice.forward(&frame).unwrap())
            .unwrap(),
        b"x"
    );
    assert_eq!(rx.decode(Kind::Binary, &frame), Err(Unverified));
    assert_eq!(rx.decode(Kind::Binary, &frame), Err(Closed));
    *frame.last_mut().unwrap() ^= 1;
    assert_eq!(
        session(Direction::ToClient).decode(Kind::Binary, &frame),
        Err(Unverified)
    );
    assert!(splice.forward(&frame[1..]).is_err());
    assert_eq!(splice.forward(&frame), Err(Closed));
    assert!(tx.encode(Kind::Binary, &vec![0; MAX_PAYLOAD + 1]).is_err());
    let mut retry = Backoff::default();
    assert_eq!(retry.retry_later(), Some(1));
    retry.refused();
    assert_eq!(retry.retry_later(), None);
}
