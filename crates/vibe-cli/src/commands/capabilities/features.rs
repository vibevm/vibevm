//! Named binary capabilities. Probes parse command lines without executing them.
specmark::scope!("spec://org.vibevm.core/vibevm/VIBEVM-SPEC#command-summary");

use crate::{cli::Cli, composition::cancellation::stop_route};

pub(crate) enum Probe {
    Parses,
    StopFile,
    McpAnnotations,
}

pub(crate) struct Feature {
    pub name: &'static str,
    pub probe: Probe,
    pub argv: &'static [&'static [&'static str]],
}

const STOP_PREFIX: &[&str] = &["--stop-file", "stop"];
const FEATURES: &[Feature] = &[
    Feature {
        name: "project-plan-only",
        probe: Probe::Parses,
        argv: &[&["install", "--plan-only"]],
    },
    Feature {
        name: "source-policy",
        probe: Probe::Parses,
        argv: &[
            &["install", "--prefer-hosting", "github"],
            &["install", "--exclude-hosting", "github"],
        ],
    },
    Feature {
        name: "activation",
        probe: Probe::Parses,
        argv: &[
            &["mcp", "enable", "vibevm", "--agent", "claude-code"],
            &[
                "skill",
                "enable",
                "example",
                "--package",
                "org.example/skill",
                "--agent",
                "claude-code",
            ],
        ],
    },
    Feature {
        name: "self-import-no-profile",
        probe: Probe::Parses,
        argv: &[&["self", "import", "./vibe", "--tag", "1.0.0", "--no-profile"]],
    },
    Feature {
        name: "stop-file:project",
        probe: Probe::StopFile,
        argv: &[&["install"], &["update"]],
    },
    Feature {
        name: "stop-file:app",
        probe: Probe::StopFile,
        argv: &[&["install", "-g", "example"]],
    },
    Feature {
        name: "mcp-tool-annotations",
        probe: Probe::McpAnnotations,
        argv: &[],
    },
];

fn probe(prefix: &[&str], argv: &[&str]) -> Result<Cli, clap::Error> {
    <Cli as clap::Parser>::try_parse_from(
        std::iter::once("vibe")
            .chain(prefix.iter().copied())
            .chain(argv.iter().copied()),
    )
}

pub(crate) fn advertised() -> Vec<String> {
    FEATURES
        .iter()
        .filter(|feature| match feature.probe {
            Probe::Parses => feature.argv.iter().all(|argv| probe(&[], argv).is_ok()),
            Probe::StopFile => feature.argv.iter().all(|argv| {
                probe(STOP_PREFIX, argv).is_ok_and(|cli| stop_route(&cli.command).is_some())
            }),
            Probe::McpAnnotations => {
                let tools = vibe_mcp::default_tools();
                !tools.is_empty() && tools.iter().all(|tool| tool.annotations().is_some())
            }
        })
        .map(|feature| feature.name.to_owned())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_feature_probe_parses() {
        for feature in FEATURES {
            let prefix = match feature.probe {
                Probe::Parses => &[][..],
                Probe::StopFile => STOP_PREFIX,
                Probe::McpAnnotations => continue,
            };
            for argv in feature.argv {
                let result = probe(prefix, argv);
                assert!(
                    result.is_ok(),
                    "{}: {argv:?}: {:?}",
                    feature.name,
                    result.err()
                );
            }
        }
    }

    #[test]
    fn stop_file_features_follow_cancellation_support() {
        let names = advertised();
        for feature in FEATURES
            .iter()
            .filter(|f| matches!(f.probe, Probe::StopFile))
        {
            let admitted = feature.argv.iter().all(|argv| {
                probe(STOP_PREFIX, argv).is_ok_and(|cli| stop_route(&cli.command).is_some())
            });
            assert_eq!(
                names.contains(&feature.name.to_string()),
                admitted,
                "{}",
                feature.name
            );
        }
    }

    #[test]
    fn todays_features_are_advertised() {
        assert_eq!(
            advertised(),
            [
                "project-plan-only",
                "source-policy",
                "activation",
                "self-import-no-profile",
                "stop-file:project",
                "stop-file:app",
                "mcp-tool-annotations",
            ]
        );
    }

    #[test]
    fn mcp_tool_annotations_probe_matches_default_tools() {
        let tools = vibe_mcp::default_tools();
        assert!(!tools.is_empty());
        assert!(tools.iter().all(|tool| tool.annotations().is_some()));
        assert!(
            advertised()
                .iter()
                .any(|name| name == "mcp-tool-annotations")
        );
    }
}
