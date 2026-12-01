//! Transport abstraction for the MCP server.
//!
//! The trait keeps the server testable without spawning a real child
//! process. Production uses [`StdioTransport`]; tests use
//! [`MemoryTransport`] which buffers input and captures output.

specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-mcp/PROP-015#server");

use std::io::{self, BufRead, BufReader, Read, Write};
use std::sync::{Arc, Mutex, mpsc};

use crate::{JsonRpcError, JsonRpcMessage, JsonRpcResponse, ServerError, jsonrpc};

/// Shared output for a transport. Each call writes one complete frame, including its newline.
/// ```
/// use vibe_mcp::{LineSink, MemoryTransport, Transport};
/// let transport = MemoryTransport::with_input("");
/// let sink = transport.sink().unwrap();
/// sink.write_line("{}").unwrap();
/// assert_eq!(transport.take_output(), "{}\n");
/// ```
pub trait LineSink: Send + Sync {
    fn write_line(&self, line: &str) -> io::Result<()>;
}

pub(crate) fn write_response(
    sink: &dyn LineSink,
    response: &JsonRpcResponse,
) -> Result<(), ServerError> {
    sink.write_line(&serde_json::to_string(response)?)?;
    Ok(())
}

#[derive(Clone, Default)]
pub(crate) struct InFlight(
    Arc<
        Mutex<
            Option<(
                serde_json::Value,
                vibe_core::cancellation::CancellationToken,
            )>,
        >,
    >,
);

impl InFlight {
    pub(crate) fn set(
        &self,
        call: Option<(
            serde_json::Value,
            vibe_core::cancellation::CancellationToken,
        )>,
    ) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = call;
    }

    fn cancel(&self, request_id: &serde_json::Value) {
        let current = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((id, token)) = current.as_ref()
            && id == request_id
        {
            token.cancel();
        }
    }
}

/// Handle transport-level messages immediately; queue other requests in arrival order.
pub(crate) fn read_requests(
    transport: &mut impl Transport,
    sink: &dyn LineSink,
    queue: mpsc::Sender<JsonRpcMessage>,
    in_flight: &InFlight,
) -> Result<(), ServerError> {
    while let Some(line) = transport.read_line()? {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let response = match jsonrpc::parse(line) {
            Err(e) => JsonRpcResponse::error(
                serde_json::Value::Null,
                JsonRpcError::parse_error(&e.to_string()),
            ),
            Ok(JsonRpcMessage::Notification(note)) => {
                if note.method == "notifications/cancelled"
                    && let Some(id) = note
                        .params
                        .as_ref()
                        .and_then(|params| params.get("requestId"))
                {
                    in_flight.cancel(id);
                }
                continue;
            }
            Ok(JsonRpcMessage::Request(req)) if req.method == "ping" => {
                JsonRpcResponse::ok(req.id, serde_json::json!({}))
            }
            Ok(msg) => {
                if queue.send(msg).is_err() {
                    break;
                }
                continue;
            }
        };
        write_response(sink, &response)?;
    }
    Ok(())
}

/// Bidirectional line-delimited transport (PROP-015 §2.1).
///
/// `read_line` returns `Ok(Some(line))` for each newline-terminated
/// chunk in the input stream, `Ok(None)` on EOF, or `Err` on I/O
/// failure. Writers append a single trailing `\n`.
///
/// ```
/// use vibe_mcp::Transport;
/// use std::io;
///
/// // A transport that yields one canned line then EOF, dropping writes.
/// struct OneShot(Option<String>);
/// impl Transport for OneShot {
///     fn read_line(&mut self) -> io::Result<Option<String>> {
///         Ok(self.0.take())
///     }
///     fn write_line(&mut self, _line: &str) -> io::Result<()> {
///         Ok(())
///     }
/// }
///
/// let mut t = OneShot(Some("hello\n".to_string()));
/// assert_eq!(t.read_line().unwrap().as_deref(), Some("hello\n"));
/// assert_eq!(t.read_line().unwrap(), None);
/// ```
pub trait Transport {
    fn read_line(&mut self) -> io::Result<Option<String>>;
    fn write_line(&mut self, line: &str) -> io::Result<()>;
    /// A shared writer enables immediate ping replies while the dispatcher is busy.
    fn sink(&self) -> Option<Arc<dyn LineSink>> {
        None
    }
}

/// Stdio transport — reads from `stdin`, writes to `stdout`. The
/// server's lifetime ties to whatever process is wrapping it; on
/// EOF the loop terminates.
///
/// ```
/// use vibe_mcp::StdioTransport;
/// // The production transport over the process's stdin/stdout.
/// let _t = StdioTransport::new();
/// ```
pub struct StdioTransport {
    reader: BufReader<io::Stdin>,
}

impl StdioTransport {
    pub fn new() -> Self {
        StdioTransport {
            reader: BufReader::new(io::stdin()),
        }
    }
}

impl Default for StdioTransport {
    fn default() -> Self {
        StdioTransport::new()
    }
}

impl Transport for StdioTransport {
    fn read_line(&mut self) -> io::Result<Option<String>> {
        let mut line = String::new();
        let n = self.reader.read_line(&mut line)?;
        if n == 0 {
            return Ok(None);
        }
        Ok(Some(line))
    }

    fn write_line(&mut self, line: &str) -> io::Result<()> {
        StdoutSink.write_line(line)
    }

    fn sink(&self) -> Option<Arc<dyn LineSink>> {
        Some(Arc::new(StdoutSink))
    }
}

struct StdoutSink;

impl LineSink for StdoutSink {
    fn write_line(&self, line: &str) -> io::Result<()> {
        let mut handle = io::stdout().lock();
        handle.write_all(line.as_bytes())?;
        handle.write_all(b"\n")?;
        handle.flush()?;
        Ok(())
    }
}

/// In-memory transport for tests. Construct with the input string;
/// after `Server::run` returns, call [`MemoryTransport::take_output`]
/// to read everything written.
///
/// ```
/// use vibe_mcp::{MemoryTransport, Transport};
/// let mut t = MemoryTransport::with_input("hello\n");
/// assert_eq!(t.read_line().unwrap().as_deref(), Some("hello\n"));
/// ```
pub struct MemoryTransport {
    input: BufReader<std::io::Cursor<Vec<u8>>>,
    output: Arc<Mutex<Vec<u8>>>,
}

impl MemoryTransport {
    pub fn with_input(s: impl Into<String>) -> Self {
        let bytes: Vec<u8> = s.into().into_bytes();
        MemoryTransport {
            input: BufReader::new(std::io::Cursor::new(bytes)),
            output: Arc::default(),
        }
    }

    pub fn take_output(&self) -> String {
        let mut guard = self.output.lock().unwrap_or_else(|e| e.into_inner());
        let bytes = std::mem::take(&mut *guard);
        String::from_utf8_lossy(&bytes).into_owned()
    }
}

impl Transport for MemoryTransport {
    fn read_line(&mut self) -> io::Result<Option<String>> {
        let mut line = String::new();
        let n = self.input.read_line(&mut line)?;
        if n == 0 {
            return Ok(None);
        }
        Ok(Some(line))
    }

    fn write_line(&mut self, line: &str) -> io::Result<()> {
        MemorySink(self.output.clone()).write_line(line)
    }

    fn sink(&self) -> Option<Arc<dyn LineSink>> {
        Some(Arc::new(MemorySink(self.output.clone())))
    }
}

struct MemorySink(Arc<Mutex<Vec<u8>>>);

impl LineSink for MemorySink {
    fn write_line(&self, line: &str) -> io::Result<()> {
        let mut guard = self.0.lock().unwrap_or_else(|e| e.into_inner());
        guard.extend_from_slice(line.as_bytes());
        guard.push(b'\n');
        Ok(())
    }
}

// `Read` re-export so `MemoryTransport`'s cursor reads through
// `read_line` cleanly without callers caring about the underlying
// type.
const _: () = {
    fn _assert_read<R: Read>() {}
    fn _check() {
        _assert_read::<std::io::Cursor<Vec<u8>>>();
    }
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_transport_round_trip() {
        let mut t = MemoryTransport::with_input("hello\nworld\n");
        assert_eq!(t.read_line().unwrap().as_deref(), Some("hello\n"));
        assert_eq!(t.read_line().unwrap().as_deref(), Some("world\n"));
        assert!(t.read_line().unwrap().is_none());
        t.write_line("response-1").unwrap();
        t.write_line("response-2").unwrap();
        let out = t.take_output();
        assert_eq!(out, "response-1\nresponse-2\n");
    }
}
