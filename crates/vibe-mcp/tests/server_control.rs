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

struct PollTool {
    entered: Mutex<mpsc::Sender<()>>,
    release: Mutex<mpsc::Receiver<()>>,
}
impl McpTool for PollTool {
    fn descriptor(&self) -> ToolDescriptor {
        ToolDescriptor {
            name: "poll".into(),
            description: "test cancellation".into(),
            input_schema: json!({"type":"object"}),
        }
    }
    fn run(&self, args: &Value, ctx: &ServerContext) -> Result<ToolOutput, ToolError> {
        self.run_controlled(args, ctx, &vibe_mcp::tools::CallControl::inert())
    }
    fn run_controlled(
        &self,
        _: &Value,
        _: &ServerContext,
        control: &vibe_mcp::tools::CallControl,
    ) -> Result<ToolOutput, ToolError> {
        self.entered.lock().unwrap().send(()).unwrap();
        let deadline = Instant::now() + WAIT;
        let release = self.release.lock().unwrap();
        let text = loop {
            if control.cancellation().is_cancelled() {
                break "stopped";
            }
            match release.recv_timeout(Duration::from_millis(5)) {
                Ok(()) => break "released",
                Err(mpsc::RecvTimeoutError::Timeout) if Instant::now() < deadline => continue,
                Err(_) => break "timed out",
            }
        };
        Ok(ToolOutput::executed(json!({}), text))
    }
}

fn cancel(input: &mpsc::Sender<String>, id: u64) {
    input.send(json!({"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":id,"reason":"test"}}).to_string()).unwrap();
}

fn poll_call() -> Script {
    let script = Script::with_poll(true);
    script.input.send(json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"poll","arguments":{}}}).to_string()).unwrap();
    script.entered.recv_timeout(WAIT).unwrap();
    script
}

#[test]
fn cancelled_notification_stops_the_in_flight_call() {
    let script = poll_call();
    cancel(&script.input, 1);
    let response = script.response();
    assert_eq!(response["id"], 1);
    assert_eq!(response["result"]["content"][0]["text"], "stopped");
    drop(script.input);
    script.server.join().unwrap().unwrap();
}

#[test]
fn cancel_for_another_request_id_is_ignored() {
    let script = poll_call();
    cancel(&script.input, 99);
    // The ping reply confirms the reader processed the unrelated cancellation.
    script
        .input
        .send(json!({"jsonrpc":"2.0","method":"ping","id":2}).to_string())
        .unwrap();
    assert_eq!(script.response()["id"], 2);
    script.release.send(()).unwrap();
    let response = script.response();
    assert_eq!(response["id"], 1);
    assert_eq!(response["result"]["content"][0]["text"], "released");
    drop(script.input);
    script.server.join().unwrap().unwrap();
}

#[test]
fn lifecycle_run_cancelled_mid_script_returns_a_cancelled_report() {
    let (input, incoming) = mpsc::channel();
    let (outgoing, output) = mpsc::channel();
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("vibe.toml"), "[package]\ngroup='org.demo'\nname='demo'\nkind='flow'\nversion='0.1.0'\n[[extension]]\nid='slow'\npoint='phase:build'\nhandler={kind='script',base='scripts/run'}\ninputs=['scripts/**']\n").unwrap();
    std::fs::create_dir(root.path().join("scripts")).unwrap();
    std::fs::write(root.path().join("scripts/run.sh"), "sleep 30\n").unwrap();
    std::fs::write(
        root.path().join("scripts/run.ps1"),
        "Start-Sleep -Seconds 30\n",
    )
    .unwrap();
    let server = thread::spawn(move || {
        let transport = ScriptedTransport {
            input: incoming,
            sink: Arc::new(ScriptedSink(Mutex::new(outgoing))),
        };
        let ctx = ServerContext::new(root.path()).with_lifecycle_execution(
            vibe_orchestrator::InstallPolicy {
                offline: true,
                ..Default::default()
            },
            None,
            false,
        );
        Server::new(transport, ctx).run()
    });
    input.send(json!({"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"lifecycle_run","arguments":{"phase":"build"},"_meta":{"progressToken":"tok"}}}).to_string()).unwrap();
    let read = |deadline: Instant| -> Value {
        serde_json::from_str(
            &output
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .unwrap(),
        )
        .unwrap()
    };
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let frame = read(deadline);
        assert_eq!(frame["method"], "notifications/progress", "{frame}");
        let event = &frame["params"]["_meta"]["org.vibevm/progress-event"];
        if event["kind"] == "start" && event["label"] == "Running contribution org.demo/demo#slow" {
            break;
        }
    }
    cancel(&input, 7);
    let deadline = Instant::now() + Duration::from_secs(25);
    let response = loop {
        let frame = read(deadline);
        if frame.get("id").is_some() {
            break frame;
        }
    };
    assert_eq!(response["id"], 7);
    assert_eq!(response["result"]["isError"], true);
    assert!(
        response["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .starts_with("cancelled: "),
        "{response}"
    );
    assert_eq!(response["result"]["structuredContent"]["ok"], false);
    drop(input);
    server.join().unwrap().unwrap();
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
        Self::with_poll(false)
    }
    fn with_poll(poll: bool) -> Self {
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
            if poll {
                server.register_tool(Box::new(PollTool {
                    entered: tool.entered,
                    release: tool.release,
                }));
            } else {
                server.register_tool(Box::new(tool));
            }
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
