//! When an application operation may ask a question (PROP-065 #attended).

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-065#attended")]
pub(super) fn prompts_allowed(
    json: bool,
    unattended: bool,
    machine_progress: bool,
    stdin_tty: bool,
    stdout_tty: bool,
) -> bool {
    !json && !unattended && !machine_progress && stdin_tty && stdout_tty
}

#[cfg(test)]
mod tests {
    use super::prompts_allowed;

    #[test]
    fn prompts_need_two_terminals_and_no_machine_output() {
        assert!(prompts_allowed(false, false, false, true, true));
        assert!(!prompts_allowed(true, false, false, true, true));
        assert!(!prompts_allowed(false, true, false, true, true));
        assert!(!prompts_allowed(false, false, true, true, true));
        assert!(!prompts_allowed(false, false, false, false, true));
        assert!(!prompts_allowed(false, false, false, true, false));
    }
}
