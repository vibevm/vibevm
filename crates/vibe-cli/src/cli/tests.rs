//! The argument grammar's reds — its own cell, so `cli.rs` stays the
//! grammar and nothing else.
use clap::Parser;
use specmark::verifies;

use super::{CleanChain, Cli, Command, PrefsSubcommand, UserCommand};

#[test]
fn prefs_supports_bare_and_typed_subcommands() {
    let bare = Cli::try_parse_from(["vibe", "prefs"]).unwrap();
    assert!(matches!(bare.command, Command::Prefs(args) if args.command.is_none()));
    let ui = Cli::try_parse_from(["vibe", "prefs", "ui", "--path", "/tmp"]).unwrap();
    assert!(
        matches!(ui.command, Command::Prefs(args) if matches!(&args.command, Some(PrefsSubcommand::Ui(a)) if a.path == std::path::Path::new("/tmp")))
    );
    let set = Cli::try_parse_from(["vibe", "prefs", "set", "vibe.ui.language", "ru"]).unwrap();
    assert!(
        matches!(set.command, Command::Prefs(args) if matches!(&args.command, Some(PrefsSubcommand::Set(a)) if a.key == "vibe.ui.language" && a.value == "ru"))
    );
    assert!(Cli::try_parse_from(["vibe", "prefs", "unknown"]).is_err());
}

#[test]
fn verbose_is_global_and_composes_with_silent_output_modes() {
    for argv in [
        vec!["vibe", "-v", "list"],
        vec!["vibe", "list", "--verbose"],
        vec!["vibe", "--json", "--verbose", "list"],
        vec!["vibe", "--quiet", "-v", "list"],
    ] {
        let cli =
            Cli::try_parse_from(&argv).unwrap_or_else(|error| panic!("parse {argv:?}: {error}"));
        assert!(cli.verbose, "{argv:?}");
    }
}

#[test]
fn no_progress_is_global_and_composes_with_verbose_and_output_modes() {
    for argv in [
        vec!["vibe", "--no-progress", "list"],
        vec!["vibe", "list", "--no-progress"],
        vec!["vibe", "--verbose", "--no-progress", "list"],
        vec!["vibe", "--json", "--no-progress", "list"],
        vec!["vibe", "--quiet", "--no-progress", "list"],
    ] {
        let cli =
            Cli::try_parse_from(&argv).unwrap_or_else(|error| panic!("parse {argv:?}: {error}"));
        assert!(cli.no_progress, "{argv:?}");
    }
}

#[test]
#[verifies("spec://org.vibevm.core/vibevm/common/PROP-054#INVOKE-RUNS-PRIORS")]
fn every_non_install_lifecycle_verb_accepts_global_flags() {
    for verb in [
        "validate", "generate", "build", "test", "create", "verify", "package", "deploy",
    ] {
        let cli = Cli::try_parse_from([
            "vibe",
            verb,
            "--json",
            "--offline",
            "--force",
            "--path",
            ".",
        ])
        .unwrap_or_else(|error| panic!("parse `{verb}`: {error}"));
        assert!(cli.json, "{verb}: --json reaches the root");
        assert!(cli.offline, "{verb}: --offline reaches the root");
        let force = match &cli.command {
            Command::Validate(args)
            | Command::Generate(args)
            | Command::Build(args)
            | Command::Test(args)
            | Command::Create(args)
            | Command::Verify(args)
            | Command::Package(args) => args.force,
            Command::Deploy(args) => args.lifecycle.force,
            _ => false,
        };
        assert!(force, "{verb}: --force reaches lifecycle freshness");
        assert!(matches!(
            (verb, cli.command),
            ("validate", Command::Validate(_))
                | ("generate", Command::Generate(_))
                | ("build", Command::Build(_))
                | ("test", Command::Test(_))
                | ("create", Command::Create(_))
                | ("verify", Command::Verify(_))
                | ("package", Command::Package(_))
                | ("deploy", Command::Deploy(_))
        ));
    }
}

#[test]
#[verifies("spec://org.vibevm.core/vibevm/common/PROP-054#CHAIN-GENERAL")]
fn non_install_lifecycle_verbs_reject_pkgrefs() {
    for verb in [
        "validate", "generate", "build", "test", "create", "verify", "package", "deploy",
    ] {
        assert!(
            Cli::try_parse_from(["vibe", verb, "flow:org.example/pkg"]).is_err(),
            "{verb} must not accept an install pkgref",
        );
    }
    for argv in [
        vec!["vibe", "build", "--exact"],
        vec!["vibe", "build", "--git", "https://example.invalid/pkg.git"],
    ] {
        assert!(
            Cli::try_parse_from(argv).is_err(),
            "non-install lifecycle verbs must reject install-only flags",
        );
    }
}

#[test]
#[verifies("spec://org.vibevm.core/vibevm/common/PROP-054#CHAIN-GENERAL")]
fn clean_accepts_every_default_lifecycle_phase() {
    for verb in [
        "validate", "install", "generate", "build", "test", "create", "verify", "package", "deploy",
    ] {
        let cli = Cli::try_parse_from(["vibe", "clean", verb])
            .unwrap_or_else(|error| panic!("parse `clean {verb}`: {error}"));
        let Command::Clean(args) = cli.command else {
            panic!("`clean {verb}` did not parse as clean");
        };
        let chain = args.chain.expect("a continuation");
        assert!(matches!(
            (verb, chain),
            ("validate", CleanChain::Validate(_))
                | ("install", CleanChain::Install(_))
                | ("generate", CleanChain::Generate(_))
                | ("build", CleanChain::Build(_))
                | ("test", CleanChain::Test(_))
                | ("create", CleanChain::Create(_))
                | ("verify", CleanChain::Verify(_))
                | ("package", CleanChain::Package(_))
                | ("deploy", CleanChain::Deploy(_))
        ));
    }
}

/// The root `--offline` parses before any subcommand (PROP-010
/// §2.5): the posture is a property of the invocation, not of one
/// subcommand.
#[test]
fn offline_flag_parses_on_the_root() {
    let cli =
        Cli::try_parse_from(["vibe", "--offline", "list"]).expect("parse `vibe --offline list`");
    assert!(cli.offline, "--offline reaches the root Cli");
    let Command::List(_) = cli.command else {
        panic!("argv did not parse to `list`");
    };
}

/// Absent the flag, the root posture is online — the default.
#[test]
fn offline_defaults_to_false_on_the_root() {
    let cli = Cli::try_parse_from(["vibe", "list"]).expect("parse `vibe list`");
    assert!(!cli.offline);
}

/// `vibe install --offline` (PROP-030 §3.1) keeps parsing to the
/// subcommand's own flag — the posture absorbs it as one more
/// input, it does not replace it. Note clap's actual mechanics for
/// a global root arg that shares its id with a subcommand arg:
/// they are one argument, so both matches carry the value. That is
/// harmless here — `install::run` resolves the posture as
/// `root_offline || args.offline`.
#[test]
fn install_local_offline_flag_still_parses() {
    let cli = Cli::try_parse_from(["vibe", "install", "--offline"])
        .expect("parse `vibe install --offline`");
    let Command::Install(args) = cli.command else {
        panic!("argv did not parse to `install`");
    };
    assert!(args.offline, "--offline reaches InstallArgs");
    assert!(cli.offline, "the shared id also sets the root field");
}

/// `vibe --offline install` sets the root posture — and, because
/// clap unifies the global root arg with the same-id subcommand
/// arg, `InstallArgs.offline` sees it too. Either way the OR in
/// `install::run` resolves the same posture.
#[test]
fn root_offline_reaches_the_install_command() {
    let cli = Cli::try_parse_from(["vibe", "--offline", "install"])
        .expect("parse `vibe --offline install`");
    assert!(cli.offline);
    let Command::Install(args) = cli.command else {
        panic!("argv did not parse to `install`");
    };
    assert!(args.offline, "the shared id carries the root flag down");
}

#[test]
fn global_application_flags_parse_and_retired_ones_are_gone() {
    let cli = Cli::try_parse_from([
        "vibe",
        "install",
        "-g",
        "org.example/demo",
        "--library",
        "usb",
        "--installer",
        "zip",
        "--force",
    ])
    .expect("parse global application install");
    let Command::Install(args) = cli.command else {
        panic!("argv did not parse to install");
    };
    assert!(args.global && args.force);
    assert_eq!(args.library.as_deref(), Some("usb"));
    assert_eq!(args.installer.as_deref(), Some("zip"));
    for retired in ["--local-source", "--from-source"] {
        assert!(
            Cli::try_parse_from(["vibe", "install", "-g", "org.example/demo", retired]).is_err()
        );
    }
    assert!(Cli::try_parse_from(["vibe", "update", "-g", "org.example/demo", "--binary"]).is_err());
    // `--library` parses without `-g`; the project home refuses it at run time
    // (spec://org.vibevm.core/vibevm/common/PROP-059#project-scope).
    assert!(
        Cli::try_parse_from(["vibe", "install", "org.example/demo", "--library", "usb"]).is_ok()
    );
}

#[test]
fn run_keeps_arguments_after_the_separator() {
    let cli = Cli::try_parse_from([
        "vibe",
        "run",
        "vibevm-doc",
        "--",
        "--no-build",
        "--port",
        "4323",
    ])
    .expect("parse run command");
    let Command::Run(args) = cli.command else {
        panic!("argv did not parse to run");
    };
    assert_eq!(args.command, "vibevm-doc");
    assert_eq!(args.args, ["--no-build", "--port", "4323"]);
}

#[test]
#[verifies("spec://org.vibevm.core/vibevm/common/PROP-074#USER-PROJECT-ROOT-GRAMMAR")]
fn the_user_verbs_inherit_global_output_and_cancellation_options() {
    for argv in [
        vec!["vibe", "user", "init", "--json"],
        vec!["vibe", "user", "--plain", "status"],
        vec!["vibe", "user", "status", "--stop-file", "/tmp/stop"],
        vec!["vibe", "--quiet", "user", "init"],
    ] {
        let cli =
            Cli::try_parse_from(&argv).unwrap_or_else(|error| panic!("parse {argv:?}: {error}"));
        let Command::User(args) = &cli.command else {
            panic!("{argv:?} did not reach the user namespace");
        };
        assert!(matches!(
            args.command,
            UserCommand::Init | UserCommand::Status
        ));
    }
}

#[test]
#[verifies("spec://org.vibevm.core/vibevm/common/PROP-074#USER-PROJECT-ROOT-GRAMMAR")]
fn neither_user_verb_takes_a_root_or_force_flag() {
    // The settings authority is the sole root selector.
    for argv in [
        vec!["vibe", "user", "init", "--path", "."],
        vec!["vibe", "user", "status", "--path", "."],
        vec!["vibe", "user", "init", "--force"],
        vec!["vibe", "user", "status", "-g"],
        vec!["vibe", "user", "init", "somewhere"],
    ] {
        assert!(
            Cli::try_parse_from(&argv).is_err(),
            "{argv:?} must not parse"
        );
    }
}

#[test]
#[verifies("spec://org.vibevm.core/vibevm/common/PROP-074#USER-PROJECT-ROOT-GRAMMAR")]
fn the_user_namespace_has_exactly_two_verbs() {
    let cli = Cli::try_parse_from(["vibe", "user", "status"]).unwrap();
    match cli.command {
        Command::User(args) => assert!(matches!(args.command, UserCommand::Status)),
        other => panic!("expected the user namespace, got {other:?}"),
    }
}

#[test]
fn package_help_localizes_new_commands_and_flags() {
    use crate::commands::tg_i18n::UiLang;
    use clap::CommandFactory;
    let cases: &[(&[&str], &[&str])] = &[
        (
            &[],
            &[
                "Искать пакеты",
                "Установить пакеты",
                "Обновить установленные",
            ],
        ),
        (
            &["registry", "spot"],
            &[
                "Показать состояние репозитория",
                "безопасную команду",
                "Искать пакеты по индексам",
                "осиротевшие публикации",
            ],
        ),
        (
            &["registry", "spot", "pkg"],
            &["Изменить подпись сообщения"],
        ),
        (
            &["registry", "spot", "pkg", "publish"],
            &[
                "Заменить существующую публикацию",
                "Удалить проверенные прежние сообщения",
            ],
        ),
        (
            &["registry", "spot", "gc"],
            &["Включить все проверенные осиротевшие архивы"],
        ),
        (&["install"], &["Повторно получить изменённую версию"]),
        (
            &["update"],
            &[
                "Повторно получить изменённую версию",
                "Обновить глобальное приложение",
            ],
        ),
    ];
    for (path, expected) in cases {
        let render = |mut command: clap::Command| {
            command.build(); // Propagate global arguments before rendering a child in isolation.
            let mut selected = &mut command;
            for name in *path {
                selected = selected.find_subcommand_mut(name).unwrap();
            }
            selected.render_long_help().to_string()
        };
        assert_eq!(
            render(super::Cli::command()),
            render(super::help_i18n::localize(
                super::Cli::command(),
                UiLang::En
            ))
        );
        let ru = render(super::help_i18n::localize(
            super::Cli::command(),
            UiLang::Ru,
        ));
        for text in *expected {
            assert!(ru.contains(text), "missing {text:?} in {path:?}: {ru}");
        }
    }
}

#[test]
fn telegram_help_localizes_without_changing_english_grammar() {
    use crate::commands::tg_i18n::UiLang;
    use clap::CommandFactory;
    for path in [&["tg", "default"][..], &["registry", "spot"], &["lang"]] {
        let render = |mut cmd: clap::Command| {
            let mut sub = &mut cmd;
            for name in path {
                sub = sub.find_subcommand_mut(name).unwrap()
            }
            sub.render_long_help().to_string()
        };
        let en = render(super::Cli::command());
        assert_eq!(
            en,
            render(super::help_i18n::localize(
                super::Cli::command(),
                UiLang::En
            ))
        );
        let ru = render(super::help_i18n::localize(
            super::Cli::command(),
            UiLang::Ru,
        ));
        assert!(ru.contains("Использование:") && ru.contains("Примеры:"))
    }
}

#[test]
fn contribute_shortcuts_preserve_global_flags_and_visible_alias() {
    use clap::CommandFactory;
    for verb in ["contrib", "contribute"] {
        let cli = Cli::try_parse_from(["vibe", verb, "--offline", "--json"]).unwrap();
        assert!(matches!(cli.command, Command::Contrib));
        assert!(cli.offline && cli.json);
        assert!(Cli::try_parse_from(["vibe", verb, "unexpected"]).is_err());
    }
    let mut command = Cli::command();
    let contrib = command.find_subcommand_mut("contrib").unwrap();
    assert_eq!(
        contrib.get_visible_aliases().collect::<Vec<_>>(),
        ["contribute"]
    );
    assert!(
        command
            .render_long_help()
            .to_string()
            .contains("contribute")
    );
}

#[test]
fn repository_browser_aliases_preserve_selection_and_offline_flag() {
    use super::{RegistrySubcommand, TgSpotSubcommand};
    assert!(
        matches!(Cli::try_parse_from(["vibe","registry"]).unwrap().command,Command::Registry(r) if r.command.is_none())
    );
    for (verbs, expected) in [
        (vec!["repo"], None),
        (vec!["repo", "demo"], Some("demo")),
        (vec!["registry", "spot", "browse"], None),
        (vec!["registry", "spot", "browse", "demo"], Some("demo")),
    ] {
        let cli =
            Cli::try_parse_from(std::iter::once("vibe").chain(verbs).chain(["--offline"])).unwrap();
        assert!(cli.offline);
        let selected = match cli.command {
            Command::Repo(a) => a.repo,
            Command::Registry(a) => match a.command.unwrap() {
                RegistrySubcommand::Spot { spot, .. } => match spot.command {
                    TgSpotSubcommand::Browse { repo } => repo,
                    _ => panic!("expected browse"),
                },
                _ => panic!("expected spot"),
            },
            _ => panic!("expected browser"),
        };
        assert_eq!(selected.as_deref(), expected);
    }
}

#[test]
fn boot_delta_requires_plan_only_and_refuses_global() {
    let cli = Cli::try_parse_from([
        "vibe",
        "install",
        "org.example/b",
        "--plan-only",
        "--boot-delta",
    ])
    .unwrap_or_else(|error| panic!("parse: {error}"));
    let Command::Install(args) = cli.command else {
        panic!("expected install");
    };
    assert!(args.boot_delta);
    let missing = Cli::try_parse_from(["vibe", "install", "org.example/b", "--boot-delta"])
        .expect_err("--boot-delta needs --plan-only");
    assert_eq!(
        missing.kind(),
        clap::error::ErrorKind::MissingRequiredArgument
    );
    let global = Cli::try_parse_from([
        "vibe",
        "install",
        "-g",
        "org.example/b",
        "--plan-only",
        "--boot-delta",
    ])
    .expect_err("--boot-delta is refused with -g");
    assert_eq!(global.kind(), clap::error::ErrorKind::ArgumentConflict);
}
