//! Interactive prompts with inline `[F1]` / `Alt+?` help panels (PROP-067 `#question`).
//!
//! Uses `crossterm` key events so `F1` works reliably across Linux, macOS, and
//! Windows terminals without conflicting with typing `?` inside free-text fields
//! such as `Description`. On list-choice prompts (no free-text entry), plain `?`
//! also toggles help alongside `F1` and `Alt+?`.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-067#question");

use console::{Term, measure_text_width};
use dialoguer::theme::Theme;
use ratatui_crossterm::crossterm::{
    event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers},
    terminal,
};
use vibe_app::Choice;

use crate::output::language::{GlyphSet, Role, paint};

use super::ask::{kept_line, list_row};
use super::{answer, key_legend, prompt_theme, space_before_question};

/// Whether a key event requests toggling the inline field help (never collides
/// with plain text input; on lists, `allow_bare_qmark` also accepts `?`).
pub(crate) fn is_help_key(key: &KeyEvent, allow_bare_qmark: bool) -> bool {
    match key.code {
        KeyCode::F(1) => true,
        KeyCode::Char('?' | 'h' | 'H' | 'р' | 'Р') if key.modifiers.contains(KeyModifiers::ALT) => {
            true
        }
        KeyCode::Char('?')
            if allow_bare_qmark && !key.modifiers.contains(KeyModifiers::CONTROL) =>
        {
            true
        }
        _ => false,
    }
}

/// Action derived from one key on a help-enabled list question.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HelpListKey {
    Move(usize),
    Choose(usize),
    ToggleHelp,
    Cancel,
    Ignore,
}

/// Pure key mapping for a list question with `[F1]` / `Alt+?` / `?` help.
pub(crate) fn help_list_key(key: &KeyEvent, selected: usize, len: usize) -> HelpListKey {
    if len == 0 {
        return HelpListKey::Cancel;
    }
    if is_help_key(key, true) {
        return HelpListKey::ToggleHelp;
    }
    match key.code {
        KeyCode::Down | KeyCode::Tab | KeyCode::Char('j') => {
            HelpListKey::Move((selected + 1) % len)
        }
        KeyCode::Up | KeyCode::BackTab | KeyCode::Char('k') => {
            HelpListKey::Move((selected + len - 1) % len)
        }
        KeyCode::Enter | KeyCode::Char(' ') => HelpListKey::Choose(selected.min(len - 1)),
        KeyCode::Esc => HelpListKey::Cancel,
        KeyCode::Char('c' | 'd') if key.modifiers.contains(KeyModifiers::CONTROL) => {
            HelpListKey::Cancel
        }
        _ => HelpListKey::Ignore,
    }
}

/// Action derived from one key on a help-enabled free-text question.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HelpTextAction {
    Continue,
    ToggleHelp,
    Submit,
    Cancel,
}

/// Pure key transition for a free-text input with `[F1]` / `Alt+?` help.
/// Plain `?` is inserted normally into `buf` so prose like `What is this?` works
/// without ever triggering help accidentally.
pub(crate) fn apply_text_key(key: &KeyEvent, buf: &mut String, has_help: bool) -> HelpTextAction {
    if has_help && is_help_key(key, false) {
        return HelpTextAction::ToggleHelp;
    }
    match key.code {
        KeyCode::Enter => HelpTextAction::Submit,
        KeyCode::Esc => HelpTextAction::Cancel,
        KeyCode::Char('c' | 'd') if key.modifiers.contains(KeyModifiers::CONTROL) => {
            HelpTextAction::Cancel
        }
        KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => {
            buf.clear();
            HelpTextAction::Continue
        }
        KeyCode::Backspace => {
            buf.pop();
            HelpTextAction::Continue
        }
        KeyCode::Char(c)
            if !c.is_control()
                && !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
        {
            if buf.len() + c.len_utf8() <= 4096 {
                buf.push(c);
            }
            HelpTextAction::Continue
        }
        _ => HelpTextAction::Continue,
    }
}

/// Format an inline help mini-article into wrapped terminal lines.
pub(crate) fn format_help_block(help: &str, columns: usize) -> Vec<String> {
    let inner_width = columns.saturating_sub(6).max(20);
    let mut out = Vec::new();
    let border = paint(Role::Dim, "  │ ");
    out.push(paint(Role::Dim, "  ┌─ [F1] / Alt+?"));
    for paragraph in help.lines() {
        if paragraph.trim().is_empty() {
            out.push(border.clone());
            continue;
        }
        for line in wrap_text(paragraph, inner_width) {
            out.push(format!("{border}{}", paint(Role::Text, &line)));
        }
    }
    out.push(paint(Role::Dim, "  └─"));
    out
}

fn wrap_text(text: &str, max_width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();
    for word in text.split_whitespace() {
        let word_w = measure_text_width(word);
        let cur_w = measure_text_width(&current);
        if !current.is_empty() && cur_w + 1 + word_w > max_width {
            lines.push(std::mem::take(&mut current));
        }
        if !current.is_empty() {
            current.push(' ');
        }
        current.push_str(word);
    }
    if current.is_empty() {
        lines.push(String::new());
    } else {
        lines.push(current);
    }
    lines
}

pub(super) fn terminal_columns(term: &Term) -> usize {
    match usize::from(term.size().1) {
        0 => 80,
        cols => cols,
    }
}

pub(super) fn physical_lines(line: &str, columns: usize) -> usize {
    measure_text_width(line).div_ceil(columns.max(1)).max(1)
}

pub(super) struct RawGuard;
impl Drop for RawGuard {
    fn drop(&mut self) {
        let _ = terminal::disable_raw_mode();
    }
}

pub(super) fn write_raw_line(term: &Term, line: &str) -> std::io::Result<()> {
    term.write_str(line)?;
    term.write_str("\r\n")
}

pub(super) fn read_press_key() -> std::io::Result<KeyEvent> {
    loop {
        if let Event::Key(key) = event::read()?
            && matches!(key.kind, KeyEventKind::Press | KeyEventKind::Repeat)
        {
            return Ok(key);
        }
    }
}

/// Choice prompt where `F1`, `Alt+?`, or `?` toggles the contextual help article inline.
pub(crate) fn choose_with_help(
    prompt: &str,
    choices: &[Choice],
    default: usize,
    help: &str,
) -> dialoguer::Result<usize> {
    match choose_opt_interruptible_with_help(prompt, choices, default, help)? {
        Some(index) => Ok(index),
        None => Err(std::io::Error::new(
            std::io::ErrorKind::Interrupted,
            "the question was interrupted",
        )
        .into()),
    }
}

/// Interruptible choice prompt with inline `[F1]` / `Alt+?` / `?` help toggle.
pub(crate) fn choose_opt_interruptible_with_help(
    prompt: &str,
    choices: &[Choice],
    default: usize,
    help: &str,
) -> dialoguer::Result<Option<usize>> {
    if choices.is_empty() {
        return Err(std::io::Error::other("answer choices are empty").into());
    }
    let term = Term::stderr();
    if !term.is_term() {
        return Err(std::io::Error::new(std::io::ErrorKind::NotConnected, "not a terminal").into());
    }
    if terminal::is_raw_mode_enabled()? {
        return Err(
            std::io::Error::other("interactive prompt requires an unowned terminal").into(),
        );
    }
    let labels: Vec<String> = choices.iter().map(Choice::label).collect();
    let theme = prompt_theme();
    space_before_question();
    key_legend();
    let mut label = String::new();
    Theme::format_prompt(&theme, &mut label, &format!("{prompt} [F1]"))
        .map_err(std::io::Error::other)?;
    let columns = terminal_columns(&term);
    let label_lines = physical_lines(&label, columns);
    let mut selected = default.min(labels.len() - 1);
    let mut show_help = false;
    let mut drawn_body_lines: usize = 0;

    terminal::enable_raw_mode()?;
    let guard = RawGuard;
    let outcome = (|| -> std::io::Result<Option<usize>> {
        write_raw_line(&term, &label)?;
        loop {
            if drawn_body_lines > 0 {
                term.clear_last_lines(drawn_body_lines)?;
            }
            drawn_body_lines = 0;
            let set = GlyphSet::detect();
            for (index, row) in labels.iter().enumerate() {
                let line = list_row(row, index == selected, set);
                drawn_body_lines += physical_lines(&line, columns);
                write_raw_line(&term, &line)?;
            }
            if show_help && !help.is_empty() {
                for line in format_help_block(help, columns) {
                    drawn_body_lines += physical_lines(&line, columns);
                    write_raw_line(&term, &line)?;
                }
            }
            term.flush()?;

            match help_list_key(&read_press_key()?, selected, labels.len()) {
                HelpListKey::Move(next) => selected = next,
                HelpListKey::ToggleHelp => show_help = !show_help,
                HelpListKey::Choose(chosen) => {
                    term.clear_last_lines(drawn_body_lines + label_lines)?;
                    return Ok(Some(chosen));
                }
                HelpListKey::Cancel => {
                    term.clear_last_lines(drawn_body_lines + label_lines)?;
                    return Ok(None);
                }
                HelpListKey::Ignore => {}
            }
        }
    })();
    drop(guard);

    match outcome? {
        Some(chosen) => {
            answer(&theme, prompt, &labels[chosen]);
            Ok(Some(chosen))
        }
        None => {
            term.write_line(&kept_line(prompt, GlyphSet::detect()))?;
            Ok(None)
        }
    }
}

/// Free-text prompt where `F1` or `Alt+?` toggles the inline help article without
/// conflicting with typing `?` or any other text.
pub(crate) fn text_with_help(
    prompt: &str,
    default: &str,
    allow_empty: bool,
    help: &str,
) -> dialoguer::Result<String> {
    let term = Term::stderr();
    if !term.is_term() {
        return super::text(prompt, default, allow_empty);
    }
    if terminal::is_raw_mode_enabled()? {
        return Err(
            std::io::Error::other("interactive prompt requires an unowned terminal").into(),
        );
    }
    space_before_question();
    let theme = prompt_theme();
    let columns = terminal_columns(&term);
    let mut buf = String::new();
    let mut show_help = false;
    let mut error_note: Option<&str> = None;
    let mut drawn_lines: usize = 0;

    terminal::enable_raw_mode()?;
    let guard = RawGuard;
    let outcome = (|| -> std::io::Result<String> {
        loop {
            if drawn_lines > 0 {
                term.clear_last_lines(drawn_lines)?;
            }
            drawn_lines = 0;
            let prompt_line = render_text_prompt_line(&theme, prompt, default, &buf)?;
            drawn_lines += physical_lines(&prompt_line, columns);
            write_raw_line(&term, &prompt_line)?;
            if let Some(err) = error_note {
                let line = format!("  {}", paint(Role::Alert, err));
                drawn_lines += physical_lines(&line, columns);
                write_raw_line(&term, &line)?;
            }
            if show_help && !help.is_empty() {
                for line in format_help_block(help, columns) {
                    drawn_lines += physical_lines(&line, columns);
                    write_raw_line(&term, &line)?;
                }
            }
            term.flush()?;

            match apply_text_key(&read_press_key()?, &mut buf, !help.is_empty()) {
                HelpTextAction::Continue => error_note = None,
                HelpTextAction::ToggleHelp => {
                    error_note = None;
                    show_help = !show_help;
                }
                HelpTextAction::Cancel => {
                    term.clear_last_lines(drawn_lines)?;
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::Interrupted,
                        "the question was interrupted",
                    ));
                }
                HelpTextAction::Submit => {
                    let value = if buf.is_empty() {
                        default.to_owned()
                    } else {
                        buf.clone()
                    };
                    if value.is_empty() && !allow_empty {
                        error_note = Some("Value cannot be empty (press [F1] for help)");
                        continue;
                    }
                    term.clear_last_lines(drawn_lines)?;
                    return Ok(value);
                }
            }
        }
    })();
    drop(guard);

    let value = outcome?;
    answer(&theme, prompt, &value);
    Ok(value)
}

fn render_text_prompt_line(
    theme: &dialoguer::theme::ColorfulTheme,
    prompt: &str,
    default: &str,
    buf: &str,
) -> std::io::Result<String> {
    let mut line = String::new();
    let label = format!("{prompt} [F1]");
    let def = (!default.is_empty()).then_some(default);
    Theme::format_input_prompt(theme, &mut line, &label, def).map_err(std::io::Error::other)?;
    if !buf.is_empty() {
        line.push_str(buf);
    }
    Ok(line)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn alt(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::ALT)
    }

    fn ctrl(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::CONTROL)
    }

    #[test]
    fn free_text_allows_question_mark_without_triggering_help() {
        let mut buf = String::from("What is this");
        assert_eq!(
            apply_text_key(&key(KeyCode::Char('?')), &mut buf, true),
            HelpTextAction::Continue
        );
        assert_eq!(buf, "What is this?");
    }

    #[test]
    fn free_text_toggles_help_on_f1_and_alt_hotkeys_without_mutating_buf() {
        let mut buf = String::from("org.acme");
        for trigger in [
            key(KeyCode::F(1)),
            alt(KeyCode::Char('?')),
            alt(KeyCode::Char('h')),
            alt(KeyCode::Char('р')),
        ] {
            assert_eq!(
                apply_text_key(&trigger, &mut buf, true),
                HelpTextAction::ToggleHelp
            );
            assert_eq!(buf, "org.acme");
        }
        assert_eq!(
            apply_text_key(&key(KeyCode::F(1)), &mut buf, false),
            HelpTextAction::Continue
        );
    }

    #[test]
    fn free_text_editing_submit_and_cancel_keys() {
        let mut buf = String::from("ab");
        assert_eq!(
            apply_text_key(&key(KeyCode::Backspace), &mut buf, true),
            HelpTextAction::Continue
        );
        assert_eq!(buf, "a");
        assert_eq!(
            apply_text_key(&ctrl(KeyCode::Char('u')), &mut buf, true),
            HelpTextAction::Continue
        );
        assert!(buf.is_empty());
        assert_eq!(
            apply_text_key(&key(KeyCode::Enter), &mut buf, true),
            HelpTextAction::Submit
        );
        assert_eq!(
            apply_text_key(&key(KeyCode::Esc), &mut buf, true),
            HelpTextAction::Cancel
        );
        assert_eq!(
            apply_text_key(&ctrl(KeyCode::Char('c')), &mut buf, true),
            HelpTextAction::Cancel
        );
    }

    #[test]
    fn list_prompt_accepts_f1_alt_and_bare_question_mark_for_help() {
        for trigger in [
            key(KeyCode::F(1)),
            alt(KeyCode::Char('?')),
            key(KeyCode::Char('?')),
        ] {
            assert_eq!(help_list_key(&trigger, 1, 3), HelpListKey::ToggleHelp);
        }
        assert_eq!(
            help_list_key(&key(KeyCode::Down), 2, 3),
            HelpListKey::Move(0)
        );
        assert_eq!(help_list_key(&key(KeyCode::Up), 0, 3), HelpListKey::Move(2));
        assert_eq!(
            help_list_key(&key(KeyCode::Enter), 1, 3),
            HelpListKey::Choose(1)
        );
        assert_eq!(help_list_key(&key(KeyCode::Esc), 1, 3), HelpListKey::Cancel);
    }

    #[test]
    fn help_block_wraps_paragraphs_with_box_border() {
        let lines = format_help_block("alpha beta gamma delta epsilon\n\nsecond paragraph", 26);
        assert!(lines.len() >= 5);
        assert!(lines.first().is_some_and(|l| l.contains("[F1]")));
        assert!(lines.last().is_some_and(|l| l.contains("└─")));
    }
}
