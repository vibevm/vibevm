//! Request-scoped byte metering shared by the upload reader and download loop.
use crate::spot::progress::{self, Phase};
use std::{
    io::Cursor,
    pin::Pin,
    task::{Context, Poll},
    time::{Duration, Instant},
};
use tokio::io::{AsyncRead, ReadBuf};
pub(super) struct Meter {
    upload: bool,
    name: String,
    total: u64,
    last: u64,
    at: Instant,
}
impl Meter {
    pub(super) fn new(upload: bool, name: &str, total: u64) -> Self {
        Self {
            upload,
            name: progress::safe_basename(name.as_ref()),
            total,
            last: 0,
            at: Instant::now(),
        }
    }
    pub(super) fn advance(&mut self, done: u64, finished: bool) {
        if done <= self.last || !progress::enabled() {
            return;
        }
        if self.last == 0
            || finished
            || done == self.total
            || done - self.last >= 256 * 1024
            || self.at.elapsed() >= Duration::from_millis(150)
        {
            self.at = Instant::now();
            self.last = done;
            progress::emit(Phase::TransferProgress {
                upload: self.upload,
                filename: self.name.clone(),
                done,
                total: self.total,
            });
        }
    }
}
pub(super) struct ProgressReader<'a> {
    inner: Cursor<&'a [u8]>,
    meter: Meter,
}
impl<'a> ProgressReader<'a> {
    pub(super) fn new(bytes: &'a [u8], name: &str) -> Self {
        Self {
            inner: Cursor::new(bytes),
            meter: Meter::new(true, name, bytes.len() as u64),
        }
    }
}
impl AsyncRead for ProgressReader<'_> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        let result = Pin::new(&mut self.inner).poll_read(cx, buf);
        if matches!(&result, Poll::Ready(Ok(()))) {
            let done = self.inner.position();
            self.meter.advance(done, false);
        }
        result
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use tokio::io::AsyncReadExt;
    #[test]
    fn chunks_are_monotonic_and_bounded() {
        let events = Arc::new(Mutex::new(Vec::new()));
        let sink = events.clone();
        let _scope = progress::scope(Arc::new(move |p| sink.lock().unwrap().push(p)));
        let data = vec![42; 800000];
        let mut r = ProgressReader::new(&data, "/private/pkg.zip");
        tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
            .block_on(async {
                let mut b = [0; 16000];
                while r.read(&mut b).await.unwrap() != 0 {}
            });
        let events = events.lock().unwrap();
        let mut last = 0;
        assert!(events.len() < 10);
        for e in events.iter() {
            let Phase::TransferProgress {
                upload: true,
                filename,
                done,
                total,
            } = e
            else {
                panic!()
            };
            assert_eq!(filename, "pkg.zip");
            assert_eq!(*total, 800000);
            assert!(*done > last);
            last = *done;
        }
        assert_eq!(last, 800000);
    }
}
