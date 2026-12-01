use vibe_test_support as _;

use serde_json::{Value, json};
use std::io;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
    mpsc,
};
use std::thread;
use std::time::{Duration, Instant};
use vibe_mcp::{
    LineSink, McpTool, Server, ServerContext, ServerError, ToolDescriptor, ToolError, ToolOutput,
    Transport,
};

const WAIT: Duration = Duration::from_secs(10);

struct ScriptedSink(Mutex<mpsc::Sender<String>>);
impl LineSink for ScriptedSink {
    fn write_line(&self, line: &str) -> io::Result<()> {
        self.0
            .lock()
            .unwrap()
            .send(line.to_owned())
            .map_err(io::Error::other)
    }
}
struct ScriptedTransport {
    input: mpsc::Receiver<String>,
    sink: Arc<ScriptedSink>,
}
impl Transport for ScriptedTransport {
    fn sink(&self) -> Option<Arc<dyn LineSink>> {
        Some(self.sink.clone())
    }
    fn read_line(&mut self) -> io::Result<Option<String>> {
        Ok(self.input.recv().ok().map(|line| line + "\n"))
    }
    fn write_line(&mut self, line: &str) -> io::Result<()> {
        self.sink.write_line(line)
    }
}

struct GateTool {
    active: Arc<AtomicUsize>,
    max_active: Arc<AtomicUsize>,
    entered: Mutex<mpsc::Sender<()>>,
    release: Mutex<mpsc::Receiver<()>>,
}
impl McpTool for GateTool {
    fn descriptor(&self) -> ToolDescriptor {
        ToolDescriptor {
            name: "gate".into(),
            description: "test gate".into(),
            input_schema: json!({"type":"object"}),
        }
    }
    fn run(&self, _: &Value, _: &ServerContext) -> Result<ToolOutput, ToolError> {
        let count = self.active.fetch_add(1, Ordering::SeqCst) + 1;
        self.max_active.fetch_max(count, Ordering::SeqCst);
        self.entered.lock().unwrap().send(()).unwrap();
        let deadline = Instant::now() + WAIT;
        let receiver = self.release.lock().unwrap();
        let released = loop {
            match receiver.recv_timeout(Duration::from_millis(5)) {
                Ok(()) => break true,
                Err(mpsc::RecvTimeoutError::Timeout) if Instant::now() < deadline => continue,
                Err(_) => break false,
            }
        };
        self.active.fetch_sub(1, Ordering::SeqCst);
        Ok(if released {
            ToolOutput::executed(json!({"released":true}), "released")
        } else {
            ToolOutput::executed(json!({}), "timed out")
        })
    }
}

struct Script {
    input: mpsc::Sender<String>,
    output: mpsc::Receiver<String>,
    entered: mpsc::Receiver<()>,
    release: mpsc::Sender<()>,
    max_active: Arc<AtomicUsize>,
    server: thread::JoinHandle<Result<(), ServerError>>,
}
impl Script {
    fn start() -> Self {
        let (input, incoming) = mpsc::channel();
        let (outgoing, output) = mpsc::channel();
        let (notify, entered) = mpsc::channel();
        let (release, gate) = mpsc::channel();
        let max_active = Arc::new(AtomicUsize::new(0));
        let tool = GateTool {
            active: Arc::default(),
            max_active: max_active.clone(),
            entered: Mutex::new(notify),
            release: Mutex::new(gate),
        };
        let server = thread::spawn(move || {
            let root = tempfile::tempdir().unwrap();
            let transport = ScriptedTransport {
                input: incoming,
                sink: Arc::new(ScriptedSink(Mutex::new(outgoing))),
            };
            let mut server = Server::new(transport, ServerContext::new(root.path()));
            server.register_tool(Box::new(tool));
            server.run()
        });
        Self {
            input,
            output,
            entered,
            release,
            max_active,
            server,
        }
    }
    fn call(&self, id: u64) {
        self.input.send(json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":"gate","arguments":{}}}).to_string()).unwrap();
    }
    fn response(&self) -> Value {
        serde_json::from_str(&self.output.recv_timeout(WAIT).unwrap()).unwrap()
    }
}

#[test]
fn ping_is_answered_while_a_tool_call_runs() {
    let script = Script::start();
    script.call(1);
    script.entered.recv_timeout(WAIT).unwrap();
    script
        .input
        .send(json!({"jsonrpc":"2.0","id":2,"method":"ping"}).to_string())
        .unwrap();
    let ping = script.response();
    assert_eq!(ping["id"], 2);
    assert_eq!(ping["result"], json!({}));
    script.release.send(()).unwrap();
    let call = script.response();
    assert_eq!(call["id"], 1);
    assert_eq!(call["result"]["content"][0]["text"], "released");
    drop(script.input);
    script.server.join().unwrap().unwrap();
}

#[test]
fn tool_calls_run_one_at_a_time_in_order() {
    let script = Script::start();
    script.call(1);
    script.entered.recv_timeout(WAIT).unwrap();
    script.call(2);
    drop(script.input);
    for _ in 0..2 {
        script.release.send(()).unwrap();
    }
    for id in [1, 2] {
        let response: Value =
            serde_json::from_str(&script.output.recv_timeout(WAIT).unwrap()).unwrap();
        assert_eq!(response["id"], id);
        assert_eq!(response["result"]["content"][0]["text"], "released");
    }
    assert_eq!(script.max_active.load(Ordering::SeqCst), 1);
    script.server.join().unwrap().unwrap();
}
