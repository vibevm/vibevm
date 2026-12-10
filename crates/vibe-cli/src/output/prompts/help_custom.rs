//! Choice prompt with an inline editable first row (`Your own: <input>`) and
//! `[F1]` / `Alt+?` contextual help (PROP-067 `#question`).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-067#question");

use console::Term;
use dialoguer::theme::Theme;
use ratatui_crossterm::crossterm::{
    event::{KeyCode, KeyEvent, KeyModifiers},
    terminal,
};

use crate::output::language::{GlyphSet, Role, paint};

use super::ask::list_row;
use super::help::{
    RawGuard, format_help_block, is_help_key, physical_lines, read_press_key, terminal_columns,
    write_raw_line,
};
use super::{answer, key_legend, prompt_theme, space_before_question};

/// Transition produced by one key press on a custom-plus-presets choice prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CustomChoiceAction {
    Move(usize),
    Edit,
    ToggleHelp,
    ChoosePreset(usize),
    SubmitCustom,
    Cancel,
    Ignore,
}

/// Pure key transition for a choice prompt whose row `0` is an inline editable
/// custom value and rows `1..=preset_len` are preset options.
pub(crate) fn apply_custom_choice_key(
    key: &KeyEvent,
    selected: usize,
    preset_len: usize,
    buf: &mut String,
) -> CustomChoiceAction {
    let total = preset_len + 1;
    if selected == 0 {
        if is_help_key(key, false) {
            return CustomChoiceAction::ToggleHelp;
        }
        return match key.code {
            KeyCode::Down | KeyCode::Tab => CustomChoiceAction::Move((selected + 1) % total),
            KeyCode::Up | KeyCode::BackTab => {
                CustomChoiceAction::Move((selected + total - 1) % total)
            }
            KeyCode::Enter => CustomChoiceAction::SubmitCustom,
            KeyCode::Esc => CustomChoiceAction::Cancel,
            KeyCode::Char('c' | 'd') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                CustomChoiceAction::Cancel
            }
            KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                buf.clear();
                CustomChoiceAction::Edit
            }
            KeyCode::Backspace => {
                buf.pop();
                CustomChoiceAction::Edit
            }
            KeyCode::Char(c)
                if !c.is_control()
                    && !key
                        .modifiers
                        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
            {
                if buf.len() + c.len_utf8() <= 256 {
                    buf.push(c);
                }
                CustomChoiceAction::Edit
            }
            _ => CustomChoiceAction::Ignore,
        };
    }

    if is_help_key(key, true) {
        return CustomChoiceAction::ToggleHelp;
    }
    match key.code {
        KeyCode::Down | KeyCode::Tab | KeyCode::Char('j') => {
            CustomChoiceAction::Move((selected + 1) % total)
        }
        KeyCode::Up | KeyCode::BackTab | KeyCode::Char('k') => {
            CustomChoiceAction::Move((selected + total - 1) % total)
        }
        KeyCode::Enter | KeyCode::Char(' ') => CustomChoiceAction::ChoosePreset(selected - 1),
        KeyCode::Esc => CustomChoiceAction::Cancel,
        KeyCode::Char('c' | 'd') if key.modifiers.contains(KeyModifiers::CONTROL) => {
            CustomChoiceAction::Cancel
        }
        _ => CustomChoiceAction::Ignore,
    }
}

/// Format the inline editable row `0` (`Your own: <buf>` or dim placeholder).
pub(crate) fn format_custom_row(
    prefix: &str,
    placeholder: &str,
    buf: &str,
    active: bool,
) -> String {
    if buf.is_empty() {
        format!("{prefix}{}", paint(Role::Dim, placeholder))
    } else if active {
        format!("{prefix}{buf}_")
    } else {
        format!("{prefix}{buf}")
    }
}

/// Choice prompt with row `0` as an inline editable `Your own: <input>` field
/// followed by `presets`, plus inline `[F1]` / `Alt+?` contextual help.
pub(crate) fn choose_with_custom_and_help(
    prompt: &str,
    custom_prefix: &str,
    custom_placeholder: &str,
    presets: &[&str],
    default: &str,
    help: &str,
) -> dialoguer::Result<String> {
    let term = Term::stderr();
    if !term.is_term() {
        return Err(std::io::Error::new(std::io::ErrorKind::NotConnected, "not a terminal").into());
    }
    if terminal::is_raw_mode_enabled()? {
        return Err(
            std::io::Error::other("interactive prompt requires an unowned terminal").into(),
        );
    }
    let (mut selected, mut custom_buf) = match presets.iter().position(|item| *item == default) {
        Some(idx) => (idx + 1, String::new()),
        None => (0, default.to_owned()),
    };

    let theme = prompt_theme();
    space_before_question();
    key_legend();
    let mut label = String::new();
    Theme::format_prompt(&theme, &mut label, &format!("{prompt} [F1]"))
        .map_err(std::io::Error::other)?;
    let columns = terminal_columns(&term);
    let label_lines = physical_lines(&label, columns);
    let mut show_help = false;
    let mut error_note: Option<&str> = None;
    let mut drawn_body_lines: usize = 0;

    terminal::enable_raw_mode()?;
    let guard = RawGuard;
    let outcome = (|| -> std::io::Result<String> {
        write_raw_line(&term, &label)?;
        loop {
            if drawn_body_lines > 0 {
                term.clear_last_lines(drawn_body_lines)?;
            }
            drawn_body_lines = 0;
            let set = GlyphSet::detect();
            let custom_text = format_custom_row(
                custom_prefix,
                custom_placeholder,
                &custom_buf,
                selected == 0,
            );
            let row0 = list_row(&custom_text, selected == 0, set);
            drawn_body_lines += physical_lines(&row0, columns);
            write_raw_line(&term, &row0)?;
            for (idx, preset) in presets.iter().enumerate() {
                let line = list_row(preset, selected == idx + 1, set);
                drawn_body_lines += physical_lines(&line, columns);
                write_raw_line(&term, &line)?;
            }
            if let Some(err) = error_note {
                let line = format!("  {}", paint(Role::Alert, err));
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

            match apply_custom_choice_key(
                &read_press_key()?,
                selected,
                presets.len(),
                &mut custom_buf,
            ) {
                CustomChoiceAction::Move(next) => {
                    selected = next;
                    error_note = None;
                }
                CustomChoiceAction::Edit => error_note = None,
                CustomChoiceAction::ToggleHelp => {
                    error_note = None;
                    show_help = !show_help;
                }
                CustomChoiceAction::ChoosePreset(idx) => {
                    term.clear_last_lines(drawn_body_lines + label_lines)?;
                    return Ok(presets[idx].to_owned());
                }
                CustomChoiceAction::SubmitCustom => {
                    let trimmed = custom_buf.trim();
                    if trimmed.is_empty() {
                        error_note = Some("Type a license name or select a preset below");
                        continue;
                    }
                    term.clear_last_lines(drawn_body_lines + label_lines)?;
                    return Ok(trimmed.to_owned());
                }
                CustomChoiceAction::Cancel => {
                    term.clear_last_lines(drawn_body_lines + label_lines)?;
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::Interrupted,
                        "the question was interrupted",
                    ));
                }
                CustomChoiceAction::Ignore => {}
            }
        }
    })();
    drop(guard);

    let chosen = outcome?;
    answer(&theme, prompt, &chosen);
    Ok(chosen)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    #[test]
    fn custom_row_accepts_text_including_jk_and_question_mark_while_f1_toggles_help() {
        let mut buf = String::new();
        for ch in ['B', 'S', 'D', '-', 'j', 'k', '?'] {
            assert_eq!(
                apply_custom_choice_key(&key(KeyCode::Char(ch)), 0, 5, &mut buf),
                CustomChoiceAction::Edit
            );
        }
        assert_eq!(buf, "BSD-jk?");
        assert_eq!(
            apply_custom_choice_key(&key(KeyCode::F(1)), 0, 5, &mut buf),
            CustomChoiceAction::ToggleHelp
        );
        assert_eq!(buf, "BSD-jk?");
        assert_eq!(
            apply_custom_choice_key(&key(KeyCode::Down), 0, 5, &mut buf),
            CustomChoiceAction::Move(1)
        );
        assert_eq!(
            apply_custom_choice_key(&key(KeyCode::Up), 0, 5, &mut buf),
            CustomChoiceAction::Move(5)
        );
        assert_eq!(
            apply_custom_choice_key(&key(KeyCode::Enter), 0, 5, &mut buf),
            CustomChoiceAction::SubmitCustom
        );
    }

    #[test]
    fn preset_rows_navigate_and_choose_presets_with_question_mark_help() {
        let mut buf = String::new();
        assert_eq!(
            apply_custom_choice_key(&key(KeyCode::Char('?')), 2, 5, &mut buf),
            CustomChoiceAction::ToggleHelp
        );
        assert_eq!(
            apply_custom_choice_key(&key(KeyCode::Char('k')), 1, 5, &mut buf),
            CustomChoiceAction::Move(0)
        );
        assert_eq!(
            apply_custom_choice_key(&key(KeyCode::Enter), 2, 5, &mut buf),
            CustomChoiceAction::ChoosePreset(1)
        );
    }
}
