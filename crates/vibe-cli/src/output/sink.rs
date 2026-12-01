//! The standard-stream writes of a run that must outlive its reader
//! (PROP-073 `#OPERATION-CLIENT-EXIT`): the client that started vibe may
//! exit or crash and close the pipes, and a failed write must never end
//! the run. `println!` and `eprintln!` panic on a broken pipe; these do not.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-073#OPERATION-CLIENT-EXIT");

use std::io::Write;

/// One line on standard output; a closed or broken stream is ignored.
pub(crate) fn out_line(text: &str) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{text}").and_then(|()| out.flush());
}

/// One line on standard error; a closed or broken stream is ignored.
pub(crate) fn err_line(text: &str) {
    let mut err = std::io::stderr().lock();
    let _ = writeln!(err, "{text}").and_then(|()| err.flush());
}

/// One JSON document on standard output.
pub(crate) fn document(text: &str) {
    out_line(text);
}

/// The JSON error envelope on standard error.
pub(crate) fn envelope(text: &str) {
    err_line(text);
}
