//! Root help groups use display metadata, not a second list of command names.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-089#HELP-HEADING-GROUPS");

use crate::commands::tg_i18n::UiLang;
use clap::Command;
use std::fmt::Write;

pub(super) const INSPECTION: usize = 1;
pub(super) const AUTHORING: usize = 2;
pub(super) const PACKAGES: usize = 3;
pub(super) const INTEGRATIONS: usize = 4;
pub(super) const WORKSPACES: usize = 5;
pub(super) const PLUMBING: usize = 6;

const GROUPS: &[(usize, &str, &str)] = &[
    (
        INSPECTION,
        "Everyday SDD & Inspection",
        "Повседневная работа и инспекция SDD",
    ),
    (
        AUTHORING,
        "Project & Spec Authoring",
        "Проект и разработка спецификаций",
    ),
    (PACKAGES, "Packages & Registry", "Пакеты и реестры"),
    (INTEGRATIONS, "Agents & MCP", "Агенты и MCP"),
    (
        WORKSPACES,
        "Workspaces & Boot",
        "Рабочие пространства и загрузка",
    ),
    (
        PLUMBING,
        "Advanced / Plumbing",
        "Расширенные и служебные команды",
    ),
];

const GUIDE: &[(&str, &str, &str)] = &[
    (
        "Where did this text come from?",
        "Откуда взялся этот текст?",
        "vibe where <phrase>",
    ),
    (
        "What would this change do?",
        "Что изменится?",
        "vibe change review <id>",
    ),
    (
        "Which requirements have test evidence?",
        "Какие требования подтверждены тестами?",
        "vibe coverage --change <id>",
    ),
    (
        "What is ready to work on?",
        "Над чем уже можно работать?",
        "vibe process status --change <id>",
    ),
    (
        "What units are in force?",
        "Какие единицы спецификации действуют?",
        "vibe units --space baseline",
    ),
    (
        "What supplies the boot lane?",
        "Из чего собрана загрузочная последовательность?",
        "vibe tree --json --schema-version 2",
    ),
];

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-089#HELP-HEADING-GROUPS")]
pub(super) fn grouped_root(mut cmd: Command) -> Command {
    // Build just the root, so its generated help command is available too.
    let _ = cmd.render_usage();
    let lang = if cmd.get_subcommand_help_heading() == Some("Команды") {
        UiLang::Ru
    } else {
        UiLang::En
    };
    let mut template = String::from("{before-help}{about}\n\n");
    template.push_str(lang.tr("{usage-heading}", "Использование:"));
    template.push_str(" {usage}\n\n");
    for &(en, ru, invocation) in GUIDE {
        let _ = writeln!(template, "{}  {invocation}", lang.tr(en, ru));
    }
    let visible = || cmd.get_subcommands().filter(|c| !c.is_hide_set());
    let width = visible()
        .map(|c| c.get_name().len())
        .max()
        .unwrap_or_default();
    for &(key, en, ru) in GROUPS {
        let _ = writeln!(template, "\n{}:", lang.tr(en, ru));
        for child in visible().filter(|c| c.get_display_order() == key) {
            command_line(&mut template, child, width);
        }
    }
    if let Some(help) = visible().find(|c| c.get_name() == "help") {
        template.push('\n');
        command_line(&mut template, help, width);
    }
    let _ = write!(
        template,
        "\n{}:\n{{options}}{{after-help}}",
        lang.tr("Options", "Параметры")
    );
    cmd.help_template(template)
}

#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-089#HELP-NAMES-NEVER-BREAK"
)]
fn command_line(template: &mut String, child: &Command, width: usize) {
    let _ = write!(template, "  {:width$}  ", child.get_name());
    if let Some(about) = child.get_about() {
        let _ = write!(template, "{about}");
    }
    let aliases: Vec<_> = child.get_visible_aliases().collect();
    if !aliases.is_empty() {
        let _ = write!(template, " [aliases: {}]", aliases.join(", "));
    }
    template.push('\n');
}
