#![deny(unsafe_code)]
use super::{runtime::serve, transport::line, unix::Pty};
use serde_json::{Value, json};
use std::{
    io::{BufReader, Write},
    os::unix::net::UnixStream,
    process::Command,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};
#[test]
fn reconnect() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("private");
    let root = dir.clone();
    let join = thread::spawn(move || {
        serve(
            &root,
            Arc::new(|_, w, h| Ok(Box::new(Pty::spawn(Command::new("/bin/cat"), w, h, 5000)?))),
        )
    });
    let start = Instant::now();
    let connect = |id: &str| {
        let token = loop {
            if let Ok(t) = std::fs::read_to_string(dir.join("token")) {
                break t;
            }
            assert!(start.elapsed() < Duration::from_secs(5));
            thread::sleep(Duration::from_millis(5))
        };
        let s = UnixStream::connect(dir.join("agents-ctl.sock")).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        let mut r = BufReader::new(s);
        writeln!(
            r.get_mut(),
            "{}",
            json!({"type":"hello","version":1,"role":"control","token":token,"clientId":id})
        )
        .unwrap();
        assert_eq!(line(&mut r, 1024).unwrap()["ok"], true);
        r
    };
    let call = |r: &mut BufReader<UnixStream>, kind: &str| -> Value {
        writeln!(r.get_mut(),"{}",json!({"id":"1","type":kind,"payload":{"session":"one","cols":80,"rows":24,"text":"marker\n","confirmed":true}})).unwrap();
        let response = line(r, 8192).unwrap();
        assert_eq!(response["ok"], true, "{response}");
        response["payload"].clone()
    };
    let mut a = connect("one");
    assert_eq!(call(&mut a, "open_or_attach")["created"], true);
    call(&mut a, "write");
    drop(a);
    let mut b = connect("two");
    assert_eq!(call(&mut b, "open_or_attach")["created"], false);
    while !call(&mut b, "snapshot")["text"]
        .as_str()
        .unwrap()
        .contains("marker")
    {
        assert!(start.elapsed() < Duration::from_secs(5));
        thread::sleep(Duration::from_millis(5))
    }
    call(&mut b, "close");
    drop(b);
    join.join().unwrap().unwrap()
}
