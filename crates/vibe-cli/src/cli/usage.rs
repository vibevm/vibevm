//! Usage errors are refusals of PROP-067 `#refusal`.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-067#refusal");

use std::ffi::OsString;
use std::io::IsTerminal;

use crate::output::language::Refusal;

/// Turn clap's plain diagnostic into a refusal, retaining original operands.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-067#refusal")]
pub(crate) fn usage_refusal(rendered: &str, args: &[OsString]) -> Refusal {
    let mut lines = rendered.lines();
    let first = lines.next().unwrap_or_default();
    let mut headline = first.strip_prefix("error: ").unwrap_or(first).to_owned();
    for line in lines.take_while(|line| !line.trim().is_empty()) {
        headline.push(' ');
        headline.push_str(line.trim());
    }
    // Only repair the two known rejected shapes. Suggestions are text, never run.
    for words in args.windows(3) {
        let Some(operand) = words[2].to_str() else {
            continue;
        };
        // A bare suggestion operand must be one literal shell word on its own.
        // Anything requiring quoting retains clap's generic --help fallback.
        if operand.is_empty()
            || operand.starts_with('-')
            || !operand.bytes().all(|byte| {
                byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b'.' | b'_' | b'-')
            })
        {
            continue;
        }
        let (command, headline, fix) = if words[0] == "kit"
            && words[1] == "init"
            && !operand.starts_with('-')
            && headline == format!("unexpected argument '{operand}' found")
        {
            (
                "vibe kit init",
                format!("unexpected argument {operand}"),
                format!("vibe kit init --file {operand}"),
            )
        } else if words[0] == "registry"
            && words[1] == "remove"
            && headline == format!("unrecognized subcommand '{operand}'")
        {
            (
                "vibe registry remove",
                format!("unrecognized subcommand {operand}"),
                format!("vibe registry remove registry {operand}"),
            )
        } else {
            continue;
        };
        return Refusal {
            code: Some("usage".to_owned()),
            headline,
            why: None,
            fix: vec![fix],
            see: Some(format!("{command} --help")),
        };
    }
    let tips: Vec<_> = rendered
        .lines()
        .filter_map(|line| line.trim().strip_prefix("tip: "))
        .collect();
    let command = rendered
        .lines()
        .find_map(|line| line.strip_prefix("Usage: "))
        .map(|usage| {
            usage
                .split_whitespace()
                .take_while(|word| !word.starts_with(['-', '[', '<']))
                .collect::<Vec<_>>()
                .join(" ")
        })
        .unwrap_or_else(|| "vibe".to_owned());
    Refusal {
        code: Some("usage".to_owned()),
        headline,
        why: (!tips.is_empty()).then(|| tips.join("; ")),
        fix: vec![format!("{command} --help")],
        see: None,
    }
}

/// Preserve clap's help/version paths and exit status; render other errors once.
pub(crate) fn exit(error: clap::Error, args: &[OsString], vocabulary: bool) -> ! {
    use clap::error::ErrorKind;
    if matches!(
        error.kind(),
        ErrorKind::DisplayHelp
            | ErrorKind::DisplayVersion
            | ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
    ) {
        error.exit();
    }
    let plain = args
        .iter()
        .any(|arg| arg == "--plain" || arg == "--json" || arg == "--quiet");
    crate::output::configure_language(
        std::io::stdout().is_terminal() && std::io::stderr().is_terminal(),
        vocabulary && !plain,
    );
    eprintln!(
        "{}",
        usage_refusal(&error.render().to_string(), args)
            .block()
            .render()
    );
    std::process::exit(error.exit_code());
}

/// Use only schema-derived contexts. Never render the original error, rejected value or suggestions.
pub(crate) fn redacted_usage_refusal(error: &clap::Error, surface: &str) -> Refusal {
    use clap::error::{ContextKind as C, ErrorKind as K};
    let context = |k| error.get(k).map(|v| v.to_string());
    let usage = context(C::Usage).unwrap_or_else(|| format!("Usage: vibe {surface}"));
    let command = usage
        .trim()
        .trim_start_matches("Usage: ")
        .split_whitespace()
        .take_while(|w| !w.starts_with(['-', '[', '<']))
        .collect::<Vec<_>>()
        .join(" ");
    let arg = || context(C::InvalidArg).unwrap_or_else(|| "argument".into());
    let headline = match error.kind() {
        K::MissingRequiredArgument => format!("missing required argument(s): {}", arg()),
        K::MissingSubcommand => "missing required subcommand".into(),
        K::UnknownArgument => "unknown argument: [REDACTED]".into(),
        K::InvalidSubcommand => "invalid subcommand: [REDACTED]".into(),
        K::ArgumentConflict => format!(
            "argument conflict: {} with {}",
            arg(),
            context(C::PriorArg).unwrap_or_else(|| "another argument".into())
        ),
        K::InvalidValue | K::ValueValidation => format!("invalid value [REDACTED] for {}", arg()),
        K::TooManyValues => format!("too many values for {}: [REDACTED]", arg()),
        other => format!("{other}: [REDACTED]"),
    };
    let why = match context(C::ValidValue) {
        Some(values) => format!("{usage}\nExpected: {values}"),
        None => usage,
    };
    Refusal {
        code: Some("usage".into()),
        headline,
        why: Some(why),
        fix: vec![format!("{command} --help")],
        see: None,
    }
}

pub(super) fn render_protected(
    error: &clap::Error,
    surface: &str,
    lang: crate::commands::tg_i18n::UiLang,
) -> String {
    let mut r = redacted_usage_refusal(error, surface);
    if lang == crate::commands::tg_i18n::UiLang::En {
        return r.block().render();
    }
    use clap::error::ErrorKind as K;
    let replace = match error.kind() {
        K::MissingRequiredArgument => (
            "missing required argument(s)",
            "отсутствуют обязательные аргументы",
        ),
        K::MissingSubcommand => (
            "missing required subcommand",
            "не указана обязательная подкоманда",
        ),
        K::UnknownArgument => ("unknown argument", "неизвестный аргумент"),
        K::InvalidSubcommand => ("invalid subcommand", "неизвестная подкоманда"),
        K::ArgumentConflict => ("argument conflict", "конфликт аргументов"),
        K::InvalidValue | K::ValueValidation => ("invalid value", "недопустимое значение"),
        K::TooManyValues => ("too many values", "слишком много значений"),
        _ => ("", " "),
    };
    if replace.0.is_empty() {
        r.headline = "Ошибка аргументов: [REDACTED]".into()
    } else {
        r.headline = r
            .headline
            .replacen(replace.0, replace.1, 1)
            .replace(" with ", " и ")
            .replace(" for ", " для ")
    };
    r.why = r.why.map(|s| {
        s.replace("Usage:", "Использование:")
            .replace("Expected:", "Допустимо:")
    });
    let mut block = r.block();
    for item in &mut block.body {
        if let crate::output::language::Line::Label(key, _) = item {
            match key.as_str() {
                "fix" => *key = "решение".into(),
                "why" => *key = "причина".into(),
                _ => {}
            }
        }
    }
    block.render()
}
