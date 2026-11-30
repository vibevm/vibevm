//! Rendering of application command results: the install / update /
//! uninstall / modify report, state changes (expose, hide, mark, hold,
//! rollback), tree removals and the outdated table (PROP-059 `#commands`,
//! PROP-065 `#modify`, `#outdated`, `#uninstall-tree`).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-059#commands");

use anyhow::Result;
use specmark::spec;
use vibe_app::{
    Change, ChangeVerb, Command as AppCommand, Outcome, RecommendationOutcome, Removal,
};
use vibe_wire::generated::application_outdated::{ApplicationOutdated, Status};
use vibe_wire::generated::application_report::{
    ApplicationReport, ApplicationReportCommand, ApplicationReportSelectedMode, Recommendation,
    RecommendationOutcome as WireOutcome,
};

use crate::commands::tg_i18n::{UiLang, current_lang};
use crate::output;
use crate::output::language::{Cell, List, Role, Row, paint, rule};

/// A library sentence as human output: identifiers lose their backticks,
/// which belong to the JSON and the logs (PROP-067 `#inline`).
pub(crate) fn prose(message: &str) -> String {
    message.replace('`', "")
}

const REPORT_PROTOCOL: &str = "vibe-application-command-report/2";

/// The report of an install, update, uninstall or modify, with the version
/// file `--write-version-file` wrote when one was asked for
/// (PROP-075 `#VERSION-FILE-WRITE`).
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#commands")]
pub(crate) fn render_written(
    ctx: &output::Context,
    outcome: &Outcome,
    written: Option<&vibe_app::WrittenVersionFile>,
) -> Result<()> {
    let command = match outcome.command {
        AppCommand::Install => ApplicationReportCommand::Install,
        AppCommand::Update => ApplicationReportCommand::Update,
        AppCommand::Uninstall => ApplicationReportCommand::Uninstall,
        AppCommand::Modify => ApplicationReportCommand::Modify,
    };
    if ctx.is_json() {
        return ctx.emit_json(&ApplicationReport {
            protocol: REPORT_PROTOCOL.into(),
            ok: true,
            command,
            application_id: outcome.slot.clone(),
            installation: outcome.key.clone(),
            message: outcome.message.clone(),
            slot_default: outcome.slot_default.clone(),
            app_root: outcome
                .app_root
                .as_deref()
                .map(vibe_core::machine_json_path),
            work: outcome.work.as_deref().map(vibe_core::machine_json_path),
            version_file: written.map(super::version_file::wire_report),
            recommended: outcome.recommended.iter().map(recommendation).collect(),
            suggested: outcome.suggested.clone(),
            selected_mode: Some(match outcome.method {
                vibe_app::Method::Shell => ApplicationReportSelectedMode::Shell,
                vibe_app::Method::Zip => ApplicationReportSelectedMode::Zip,
                vibe_app::Method::TarGz => ApplicationReportSelectedMode::TarGz,
                vibe_app::Method::Exe => ApplicationReportSelectedMode::Exe,
                vibe_app::Method::Msi => ApplicationReportSelectedMode::Msi,
                vibe_app::Method::SourceBuild => ApplicationReportSelectedMode::SourceBuild,
                vibe_app::Method::Steps => ApplicationReportSelectedMode::Steps,
            }),
        });
    }
    let lang = current_lang();
    ctx.trailer(&human_message(&outcome.message, lang));
    if let Some(work) = &outcome.work {
        ctx.summary(&format!(
            "  {} {}",
            lang.tr("work directory kept", "рабочая директория сохранена"),
            paint(Role::Accent, &work.display().to_string())
        ));
    }
    if let Some(written) = written {
        super::version_file::report(ctx, "vibe install -g", written);
    }
    // What the author recommended and what became of it — after it
    // happened, as the plan said it before (`PROP-077#APP-RECOMMENDS`) —
    // and the suggestions, which install nothing and are only ever seen
    // (`#SUGGESTS-UNCHANGED`).
    for line in &outcome.recommended {
        let name = if line.package.is_empty() {
            lang.tr("recommendations", "рекомендации").to_owned()
        } else {
            line.package.clone()
        };
        let state = match (&line.key, line.outcome) {
            (Some(key), RecommendationOutcome::Installed) => {
                format!("{} {key}", lang.tr("installed", "установлено"))
            }
            (Some(key), RecommendationOutcome::Satisfied) => {
                format!("{} {key}", lang.tr("already installed", "уже установлено"))
            }
            _ => lang.tr("skipped", "пропущено").to_owned(),
        };
        let because = match &line.reason {
            Some(reason) => format!(" — {}", prose(reason)),
            None => String::new(),
        };
        ctx.summary(&format!(
            "  {} {} · {state}{because}",
            lang.tr("recommended", "рекомендуется"),
            paint(Role::Accent, &name)
        ));
    }
    if !outcome.suggested.is_empty() {
        ctx.summary(&format!(
            "  {} {}",
            lang.tr(
                "suggested (never installed)",
                "предлагается (не устанавливается)"
            ),
            outcome.suggested.join(", ")
        ));
    }
    Ok(())
}

/// The same report for the commands that write no version file.
pub(crate) fn render(ctx: &output::Context, outcome: &Outcome) -> Result<()> {
    render_written(ctx, outcome, None)
}

/// The report of `expose`, `hide`, `mark`, `hold`, `unhold`, `rollback`.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#commands")]
pub(crate) fn render_change(ctx: &output::Context, change: &Change) -> Result<()> {
    let command = match change.verb {
        ChangeVerb::Expose => ApplicationReportCommand::Expose,
        ChangeVerb::Hide => ApplicationReportCommand::Hide,
        ChangeVerb::Mark => ApplicationReportCommand::Mark,
        ChangeVerb::Hold => ApplicationReportCommand::Hold,
        ChangeVerb::Unhold => ApplicationReportCommand::Unhold,
        ChangeVerb::Rollback => ApplicationReportCommand::Rollback,
    };
    if ctx.is_json() {
        return ctx.emit_json(&ApplicationReport {
            // A state change writes no version file.
            version_file: None,
            protocol: REPORT_PROTOCOL.into(),
            ok: true,
            command,
            application_id: change.slot.clone(),
            installation: change.key.clone(),
            message: change.message.clone(),
            slot_default: change.slot_default.clone(),
            app_root: None,
            work: None,
            selected_mode: None,
            // A state change installs nothing, so it recommends nothing.
            recommended: Vec::new(),
            suggested: Vec::new(),
        });
    }
    ctx.trailer(&format!(
        "{} · {}",
        change.slot,
        human_message(&change.message, current_lang())
    ));
    Ok(())
}

/// A removal: the plan of `--plan-only`, the removed installations of
/// `autoremove`, or the uninstall report of the named installation.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#commands")]
pub(crate) fn render_removal(ctx: &output::Context, removal: &Removal) -> Result<()> {
    let report = &removal.report;
    if let (Some(outcome), false) = (&removal.outcome, report.plan_only) {
        return render(ctx, outcome);
    }
    if ctx.is_json() {
        return ctx.emit_json(report);
    }
    let lang = current_lang();
    let heading = if report.plan_only {
        lang.tr("removal plan", "план удаления")
    } else {
        lang.tr("removed", "удалено")
    };
    println!(
        "{heading}: {} {}",
        report.installations.len(),
        lang.tr("installation(s)", "установок")
    );
    for (index, installation) in report.installations.iter().enumerate() {
        let reason = serde_json::to_value(&installation.reason)
            .ok()
            .and_then(|value| value.as_str().map(str::to_owned))
            .unwrap_or_default();
        println!("  {}. {} ({reason})", index + 1, installation.key);
        if ctx.is_quiet() {
            continue;
        }
        for action in &installation.actions {
            let kind = serde_json::to_value(&action.kind)
                .ok()
                .and_then(|value| value.as_str().map(str::to_owned))
                .unwrap_or_default();
            match &action.step {
                Some(step) => println!("     {kind} `{step}`: {}", action.detail),
                None => println!("     {kind}: {}", action.detail),
            }
        }
    }
    if !report.orphans.is_empty() {
        println!(
            "{} {} {}",
            lang.tr("orphans nothing requires any more:", "больше не требуются:"),
            report.orphans.join(", "),
            lang.tr(
                "(remove them with --autoremove or `vibe app autoremove`)",
                "(удалите их с помощью --autoremove или `vibe app autoremove`)"
            ),
        );
    }
    Ok(())
}

/// `vibe app outdated`: a table, or the `vibe-app-outdated/1` document.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#commands")]
pub(crate) fn render_outdated(ctx: &output::Context, report: &ApplicationOutdated) -> Result<()> {
    if ctx.is_json() {
        return ctx.emit_json(report);
    }
    println!("{}", outdated_text(report));
    Ok(())
}

fn outdated_text(report: &ApplicationOutdated) -> String {
    outdated_text_in(report, current_lang())
}

fn outdated_text_in(report: &ApplicationOutdated, lang: UiLang) -> String {
    if report.installations.is_empty() && lang == UiLang::Ru {
        return "Приложения не установлены.".to_owned();
    }
    let outdated = report
        .installations
        .iter()
        .filter(|row| row.status == Status::Outdated)
        .count();
    let heading = rule(
        lang.tr("outdated", "устарело"),
        Some(&format!(
            "{outdated} {} {}",
            lang.tr("of", "из"),
            report.installations.len()
        )),
    );
    let rows = report.installations.iter().map(|row| {
        let status = match row.status {
            Status::Current => lang.tr("current", "актуально"),
            Status::Outdated => lang.tr("outdated", "устарело"),
            Status::Held => lang.tr("held", "отложено"),
            Status::Unknown => lang.tr("unknown", "неизвестно"),
        };
        let latest = row.latest.as_deref().unwrap_or("?");
        let mut cells = vec![
            Cell::new(&row.key, Role::Accent),
            Cell::text(format!("{} → {latest}", row.installed)),
            Cell::text(format!("[{status}]")),
        ];
        if row.hidden {
            cells.push(Cell::new(lang.tr("[hidden]", "[скрыто]"), Role::Dim));
        }
        let mut rendered = Row::new(cells);
        if let Some(reason) = &row.reason {
            rendered = rendered.child(outdated_reason(reason, lang));
        }
        rendered
    });
    format!("{heading}\n{}", List::new(rows.collect()).render())
}

fn outdated_reason(reason: &str, lang: UiLang) -> String {
    if lang == UiLang::Ru
        && reason.to_lowercase().contains("content hash changed")
        && reason.contains('→')
        && reason.contains("--refresh")
    {
        return prose(reason)
            .replace("Content hash changed", "Хэш содержимого изменился")
            .replace("content hash changed", "хэш содержимого изменился")
            .replace("; run ", "; выполните ");
    }
    prose(reason)
}

fn human_message(message: &str, lang: UiLang) -> String {
    let message = prose(message);
    if lang == UiLang::En {
        return message;
    }
    let mut translated = message;
    for (en, ru) in [
        ("installed ", "Установлено "),
        ("updated ", "Обновлено "),
        ("removed ", "Удалено "),
        ("modified ", "Изменено "),
        ("replaced ", "Заменено "),
        ("exposed ", "Открыто "),
        ("hidden ", "Скрыто "),
        ("marked ", "Отмечено "),
        ("held ", "Отложено "),
        ("rolled back ", "Откат "),
        ("released the hold on ", "Снята отсрочка с "),
    ] {
        if let Some(rest) = translated.strip_prefix(en) {
            translated = format!("{ru}{rest}");
            break;
        }
    }
    translated
}

/// One recommendation as the report carries it (`PROP-077#APP-RECOMMENDS`).
fn recommendation(line: &vibe_app::Recommendation) -> Recommendation {
    Recommendation {
        package: line.package.clone(),
        by: line.by.clone(),
        key: line.key.clone(),
        outcome: match line.outcome {
            RecommendationOutcome::Installed => WireOutcome::Installed,
            RecommendationOutcome::Satisfied => WireOutcome::Satisfied,
            RecommendationOutcome::Skipped => WireOutcome::Skipped,
            RecommendationOutcome::Planned => WireOutcome::Planned,
        },
        reason: line.reason.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn russian_outdated_and_english_keep_wire_values() {
        let installations = ["current", "outdated", "held", "unknown"].iter().map(|status| serde_json::json!({
                "key": status, "slot": status,
                "package": {"group": "org.example", "name": "app", "version": "1.0.0"},
                "held": *status == "held", "installed": "1.0.0", "latest": "1.0.0",
                "status": status, "hidden": *status == "held",
                "reason": if *status == "outdated" { Some("Content hash changed: abc → def; run `vibe install -g org.example/app@=1.0.0 --refresh`") } else { None }
            })).collect::<Vec<_>>();
        let report: ApplicationOutdated = serde_json::from_value(
            serde_json::json!({"protocol":"vibe-app-outdated/1","installations":installations}),
        )
        .expect("report");
        let json = serde_json::to_value(&report).expect("wire");
        let ru = outdated_text_in(&report, UiLang::Ru);
        for text in [
            "1 из 4",
            "[актуально]",
            "[устарело]",
            "[отложено]",
            "[неизвестно]",
            "[скрыто]",
            "Хэш содержимого изменился: abc → def",
            "vibe install -g org.example/app@=1.0.0 --refresh",
        ] {
            assert!(ru.contains(text), "{ru}");
        }
        let en = outdated_text_in(&report, UiLang::En);
        assert!(
            en.contains("1 of 4")
                && en.contains("[outdated]")
                && en.contains("Content hash changed")
        );
        assert_eq!(json, serde_json::to_value(&report).expect("wire"));
        let empty = ApplicationOutdated {
            protocol: "vibe-app-outdated/1".into(),
            installations: vec![],
        };
        assert_eq!(
            outdated_text_in(&empty, UiLang::Ru),
            "Приложения не установлены."
        );
    }

    #[test]
    fn report_messages_use_explicit_language() {
        assert_eq!(
            human_message("installed `org/app`", UiLang::En),
            "installed org/app"
        );
        assert_eq!(
            human_message("installed `org/app`", UiLang::Ru),
            "Установлено org/app"
        );
        assert_eq!(
            human_message("updated `org/app`", UiLang::Ru),
            "Обновлено org/app"
        );
        assert_eq!(
            human_message("removed `org/app`", UiLang::Ru),
            "Удалено org/app"
        );
        assert_eq!(
            human_message("modified `org/app`", UiLang::Ru),
            "Изменено org/app"
        );
    }

    #[test]
    fn outdated_rows_show_state() {
        let report: ApplicationOutdated = serde_json::from_value(serde_json::json!({
            "protocol": "vibe-app-outdated/1",
            "installations": [
                {
                    "key": "org.example/node",
                    "slot": "node",
                    "package": {
                        "group": "org.example",
                        "name": "node",
                        "version": "22.23.4"
                    },
                    "held": false,
                    "installed": "22.23.4",
                    "latest": "24.22.2",
                    "status": "outdated",
                    "hidden": false,
                    "reason": null
                },
                {
                    "key": "org.example/held",
                    "slot": "held",
                    "package": {
                        "group": "org.example",
                        "name": "held",
                        "version": "1.0.0"
                    },
                    "held": true,
                    "installed": "1.0.0",
                    "latest": null,
                    "status": "held",
                    "hidden": true,
                    "reason": "held by user"
                }
            ]
        }))
        .expect("synthetic outdated report");
        let rendered = outdated_text_in(&report, UiLang::En);
        let text = console::strip_ansi_codes(&rendered);
        let mut lines = text.lines();
        let heading = lines.next().expect("outdated rule");
        assert!(heading.contains("outdated"), "{text}");
        assert!(heading.ends_with("1 of 2"), "{text}");
        assert!(heading.starts_with("── ") || heading.starts_with("-- "));
        let outdated = lines.next().expect("outdated row");
        assert!(outdated.contains("org.example/node"), "{text}");
        assert!(outdated.contains("22.23.4 → 24.22.2"), "{text}");
        assert!(outdated.contains("[outdated]"), "{text}");
        assert!(!outdated.contains("[hidden]"), "{text}");
        let held = lines.next().expect("held row");
        assert!(held.contains("org.example/held"), "{text}");
        assert!(held.contains("1.0.0 → ?"), "{text}");
        assert!(held.contains("[held]"), "{text}");
        assert!(held.contains("[hidden]"), "{text}");
        let reason = lines.next().expect("reason child");
        assert!(reason.contains("held by user"), "{text}");
        assert!(reason.contains('└') || reason.contains('\\'), "{text}");
        assert_eq!(text.matches("[outdated]").count(), 1);
        assert_eq!(text.matches("[held]").count(), 1);
        assert_eq!(text.matches("[hidden]").count(), 1);
        assert!(lines.next().is_none(), "unexpected action trailer: {text}");
    }
}
