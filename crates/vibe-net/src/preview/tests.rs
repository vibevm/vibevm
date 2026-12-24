#![deny(unsafe_code)]
use super::*;
use guard::Refusal;
use route::*;
use std::{
    net::SocketAddr,
    sync::atomic::{AtomicUsize, Ordering::*},
};
struct Mock {
    calls: AtomicUsize,
    session: Arc<Session>,
}
impl Transport for Mock {
    fn resolve(&self, url: &Url) -> Result<Vec<SocketAddr>, Refusal> {
        Ok(vec![
            if url.path() == "/blocked" {
                "127.0.0.1:80"
            } else {
                "8.8.8.8:443"
            }
            .parse()
            .unwrap(),
        ])
    }
    fn get(
        &self,
        url: &Url,
        addresses: &[SocketAddr],
        proxy: Option<&Url>,
        _: Instant,
    ) -> Result<Hop, Refusal> {
        self.calls.fetch_add(1, SeqCst);
        if proxy.is_some() {
            if url.path() == "/drift" {
                self.session.retire()
            }
            return Err(Refusal::Unavailable);
        }
        assert!(!addresses.is_empty());
        let location = match url.path() {
            "/loop" => Some("/loop".into()),
            "/private" => Some("http://[::1]".into()),
            "/redirect" => Some("/final".into()),
            _ => None,
        };
        Ok(Hop {
            status: if location.is_some() { 302 } else { 200 },
            location,
            mime: "text/html".into(),
            length: None,
            body: Box::new(std::io::Cursor::new(b"<title>OK</title></head>")),
        })
    }
}
fn setup() -> (Context, Arc<Mock>) {
    let session = Arc::new(Session::default());
    let transport = Arc::new(Mock {
        calls: 0.into(),
        session: session.clone(),
    });
    (
        Context {
            session,
            transport: transport.clone(),
            env: Env::new(),
            fallback: None,
        },
        transport,
    )
}
fn url(path: &str) -> Url {
    Url::parse(&format!("https://example.test/{path}")).unwrap()
}
#[test]
fn redirects() {
    let (ctx, m) = setup();
    let end = Instant::now() + Duration::from_secs(1);
    assert!(matches!(
        ctx.fetch(url("loop"), false, 0, end),
        Err(Refusal::Redirects)
    ));
    assert_eq!(m.calls.load(SeqCst), 5);
    assert!(matches!(
        ctx.fetch(url("private"), false, 0, end),
        Err(Refusal::BlockedAddress)
    ));
    assert_eq!(m.calls.load(SeqCst), 6)
}
#[test]
fn pac() {
    let (mut ctx, m) = setup();
    ctx.fallback = Some(Arc::new(|_| Ok(Route::Proxies(vec![url("")], true))));
    let end = Instant::now() + Duration::from_secs(1);
    assert!(matches!(
        ctx.fetch(url("blocked"), false, 0, end),
        Err(Refusal::BlockedAddress)
    ));
    assert!(matches!(
        ctx.fetch(url("drift"), false, 0, end),
        Err(Refusal::Policy)
    ));
    assert_eq!(m.calls.load(SeqCst), 2)
}
#[test]
fn caching() {
    let (ctx, m) = setup();
    let service = Previews::with_context(ctx);
    assert_eq!(
        service.page(url("redirect")).unwrap().url,
        url("final").as_str()
    );
    service.page(url("redirect#again")).unwrap();
    assert_eq!(m.calls.load(SeqCst), 2);
    m.session.apply(Default::default(), |_| true);
    service.page(url("redirect")).unwrap();
    assert_eq!(m.calls.load(SeqCst), 4);
    assert!(
        service
            .document(Url::parse("http://x.test").unwrap(), 100)
            .is_none()
    );
    assert_eq!(m.calls.load(SeqCst), 4)
}
#[test]
fn fifo() {
    let mut c = Cache::default();
    for i in 0..301 {
        c.put(i.to_string(), 0, i, 10, 600)
    }
    assert_eq!(c.get("0", 0), None);
    assert_eq!(c.get("1", 0), Some(1));
    c.put("huge".into(), 0, 1, 20 * 1024 * 1024 - 4, 600);
    assert_eq!(c.entries.len(), 1);
    assert_eq!(c.get("huge", 1), None)
}

#[test]
fn retired_stream() {
    let (ctx, m) = setup();
    let (_, mut hop) = ctx
        .fetch(
            url("final"),
            false,
            0,
            Instant::now() + Duration::from_secs(1),
        )
        .unwrap();
    m.session.retire();
    assert!(hop.body.read(&mut [0; 16]).is_err());
}
