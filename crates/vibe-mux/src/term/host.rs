#![deny(unsafe_code)]
use super::*;
impl Terminal {
    pub fn host_events(&mut self) -> impl Iterator<Item = (Instant, bool, Event)> + '_ {
        self.state.live_events.drain(..)
    }
    pub fn feed_host(&mut self, bytes: &[u8]) -> Vec<u8> {
        self.state.host = true;
        let reply = self.feed(bytes);
        self.state.host = false;
        reply
    }
    // The parser normalizes an omitted parameter and explicit zero alike.
    // Only CSI ? u is a query; CSI ? 0 u is already a reply.
    pub(super) fn advance_chunk(&mut self, chunk: &[u8]) {
        let mut start = 0;
        for (i, &byte) in chunk.iter().enumerate() {
            if byte == b'u' {
                if i > 0 {
                    self.state.query_suffix = chunk[i - 1];
                }
                self.parser.advance(&mut self.state, &chunk[start..=i]);
                start = i + 1;
            }
        }
        if start < chunk.len() {
            self.parser.advance(&mut self.state, &chunk[start..]);
        }
        if let Some(last) = chunk.last() {
            self.state.query_suffix = *last;
        }
    }
}
#[test]
fn split_query_and_reply() {
    let mut t = Terminal::new(40, 8, 0);
    t.feed(b"\x1b[?");
    assert_eq!(t.feed(b"u"), b"\x1b[?0u");
    assert!(t.feed(b"\x1b[?0u\x1b[?7u").is_empty());
}
