specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-060#VERBOSE");

#[cfg(test)]
pub(super) use vibe_wire::behaviour::progress_event::MAX_MESSAGE_CHARS;

pub(super) fn sanitize(input: &str) -> String {
    vibe_wire::behaviour::progress_event::sanitize_progress_text(input)
}

pub(crate) fn sanitize_progress_text(input: &str) -> String {
    sanitize(input)
}
