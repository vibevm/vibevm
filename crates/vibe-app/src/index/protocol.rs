//! Which protocol an index document *is*, and which one the writer writes
//! (`PROP-059#index`, `#proxy-index-upgrade`).
//!
//! Reading admits the closed set `/3`…`/9`, promoting each older generation
//! through the typed `upgrade*` modules; writing emits **the lowest protocol
//! that carries what the home actually retains**, which is the whole reason
//! a home that uses none of a generation's facts keeps its old format and
//! every existing PATH proxy goes on reading it.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-059#proxy-index-upgrade");

use super::*;

impl Index {
    /// Read the exact protocol's closed schema; loading never writes a migration.
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        Self::parse_with_protocol(bytes).map(|(index, _)| index)
    }

    pub(super) fn parse_with_protocol(bytes: &[u8]) -> Result<(Self, u8), String> {
        #[derive(serde::Deserialize)]
        struct Header {
            protocol: String,
        }
        let header: Header = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        let document = match header.protocol.as_str() {
            retired::PROTOCOL => {
                retired::validate(bytes, None)?;
                // Retired dispatcher records are inert, not modern installations.
                return Ok((Self::default(), 1));
            }
            LEGACY_PROTOCOL => {
                upgrade_eight::promote(upgrade_seven::promote(upgrade_six::promote(
                    upgrade_five::promote(upgrade_four::promote(upgrade::promote(
                        serde_json::from_slice::<
                            vibe_wire::generated::application::e2::index::ApplicationIndex,
                        >(bytes)
                        .map_err(|e| e.to_string())?,
                    ))),
                )))
            }
            FOUR_PROTOCOL => upgrade_eight::promote(upgrade_seven::promote(upgrade_six::promote(
                upgrade_five::promote(upgrade_four::promote(
                    serde_json::from_slice(bytes).map_err(|e| e.to_string())?,
                )),
            ))),
            EVIDENCE_PROTOCOL => upgrade_eight::promote(upgrade_seven::promote(
                upgrade_six::promote(upgrade_five::promote(
                    serde_json::from_slice(bytes).map_err(|e| e.to_string())?,
                )),
            )),
            PATHS_PROTOCOL => upgrade_eight::promote(upgrade_seven::promote(upgrade_six::promote(
                serde_json::from_slice(bytes).map_err(|e| e.to_string())?,
            ))),
            WEAK_PROTOCOL => upgrade_eight::promote(upgrade_seven::promote(
                serde_json::from_slice(bytes).map_err(|e| e.to_string())?,
            )),
            EXTRAS_PROTOCOL => {
                upgrade_eight::promote(serde_json::from_slice(bytes).map_err(|e| e.to_string())?)
            }
            INDEX_PROTOCOL => serde_json::from_slice(bytes).map_err(|e| e.to_string())?,
            _ => return Err("unsupported application index protocol".into()),
        };
        Self::from_wire(document).map(|index| {
            (
                index,
                match header.protocol.as_str() {
                    INDEX_PROTOCOL => 9,
                    EXTRAS_PROTOCOL => 8,
                    WEAK_PROTOCOL => 7,
                    PATHS_PROTOCOL => 6,
                    EVIDENCE_PROTOCOL => 5,
                    FOUR_PROTOCOL => 4,
                    _ => 3,
                },
            )
        })
    }

    /// Whether any retained data needs the current closed index4 reader.
    pub(crate) fn requires_reader_four(&self) -> bool {
        self.installations.values().any(|r| {
            r.configuration.is_some() || r.pending.is_some() || !r.secret_origins.is_empty()
        })
    }

    /// Whether any retained data needs the current closed index6 reader:
    /// an exposed payload directory, a slot switched off, or a slot's
    /// applied link-directory PATH entries (`PROP-059#path-directories`,
    /// `#slot-off`).
    pub(crate) fn requires_reader_six(&self) -> bool {
        self.installations.values().any(|r| !r.path_dirs.is_empty())
            || self
                .slots
                .values()
                .any(|state| state.off || !state.path_env.is_empty())
    }

    /// Whether any retained data needs the current closed index7 reader:
    /// the template a rendered manifest was produced from, a declared
    /// migration entry, or a recorded migration outcome (`PROP-075`
    /// `#TEMPLATE-LOCK-RECORD`, `#MIGRATION-DECLARATION`,
    /// `#MIGRATION-FAILURE`).
    pub(crate) fn requires_reader_seven(&self) -> bool {
        self.installations
            .values()
            .any(|r| r.template.is_some() || !r.migrations.is_empty() || !r.migrated.is_empty())
    }

    /// Whether any retained data needs the current closed index8 reader: a
    /// weak requirer edge (`PROP-077#APP-RECOMMENDS-MECHANICS`), or an
    /// ecosystem adapter's record of what it last applied and last observed
    /// (`PROP-075#SLOT-EXTRAS`). Two phases' facts, one generation and one
    /// predicate — which is exactly why this reads as the ladder's rung and
    /// not as the weak edge's own question.
    ///
    /// A record that retains nothing does not count, and is not written
    /// either: an adapter that only ever skipped must not push a home onto
    /// a reader its PATH proxies may not have.
    pub(crate) fn requires_reader_eight(&self) -> bool {
        self.installations.values().any(|r| {
            r.lifecycle.requires.iter().any(|edge| edge.weak)
                || r.extras.iter().any(|record| !record.is_empty())
        })
    }

    /// Whether any retained data needs the current closed index9 reader: an
    /// installation setting `system_launcher == Some(true)` or a launcher
    /// setting non-empty `env` or `system_launcher == Some(true)`
    /// (`PROP-059#proxy-index-upgrade`, `PROP-059#launcher-runtime`).
    pub(crate) fn requires_reader_nine(&self) -> bool {
        self.installations.values().any(|r| {
            r.system_launcher == Some(true)
                || r.launchers.iter().any(|launcher| {
                    !launcher.env.is_empty() || launcher.system_launcher == Some(true)
                })
        })
    }

    pub(crate) fn minimum_reader(&self) -> u8 {
        if self.requires_reader_nine() {
            9
        } else if self.requires_reader_eight() {
            8
        } else if self.requires_reader_seven() {
            7
        } else if self.requires_reader_six() {
            6
        } else if self
            .installations
            .values()
            .any(|r| r.source_evidence.is_some())
        {
            5
        } else if self.requires_reader_four() {
            4
        } else {
            3
        }
    }
}

/// Whether `document`'s declared protocol can carry every fact it holds
/// (`PROP-059#index`, `#proxy-index-upgrade`).
///
/// One guard per generation, in generation order, and each one **refuses**
/// rather than dropping the fact: a reader that silently dropped a weak
/// edge would orphan a recommendation, and one that dropped an ecosystem
/// adapter's record would claim a version carries nothing. It lives here
/// rather than in `from_wire` because "which protocol carries what" is
/// this module's whole subject.
pub(super) fn carries(document: &wire::ApplicationIndex) -> Result<(), String> {
    if document.protocol != INDEX_PROTOCOL
        && document.protocol != EXTRAS_PROTOCOL
        && document.protocol != WEAK_PROTOCOL
        && document.protocol != PATHS_PROTOCOL
        && document.protocol != EVIDENCE_PROTOCOL
        && document.protocol != FOUR_PROTOCOL
        && document.protocol != LEGACY_PROTOCOL
    {
        return Err(format!(
            "protocol `{}` is not `{INDEX_PROTOCOL}`",
            document.protocol
        ));
    }
    if document.protocol == LEGACY_PROTOCOL
        && document.installations.values().any(|r| {
            r.configuration.is_some() || r.pending.is_some() || !r.secret_origins.is_empty()
        })
    {
        return Err(
            "protocol3 cannot retain common configuration or pending operation state".into(),
        );
    }
    if (document.protocol == LEGACY_PROTOCOL || document.protocol == FOUR_PROTOCOL)
        && document
            .installations
            .values()
            .any(|r| r.source_evidence.is_some())
    {
        return Err("source evidence requires application index5".into());
    }
    if document.protocol != INDEX_PROTOCOL
        && document.protocol != EXTRAS_PROTOCOL
        && document.protocol != WEAK_PROTOCOL
        && document.protocol != PATHS_PROTOCOL
        && (document
            .installations
            .values()
            .any(|r| !r.path_dirs.is_empty())
            || document
                .slots
                .values()
                .any(|slot| slot.off || !slot.path_env.is_empty()))
    {
        return Err(
            "exposed payload directories and slot off state require application index6".into(),
        );
    }
    if document.protocol != INDEX_PROTOCOL
        && document.protocol != EXTRAS_PROTOCOL
        && document.protocol != WEAK_PROTOCOL
        && document
            .installations
            .values()
            .any(|r| r.template.is_some() || !r.migrations.is_empty() || !r.migrated.is_empty())
    {
        return Err("template provenance and migration records require application index7".into());
    }
    // The two facts `/8` carries, from two phases, in one guard: a weak
    // requirer edge (`PROP-077#APP-RECOMMENDS-MECHANICS`) and an
    // ecosystem adapter's record (`PROP-075#SLOT-EXTRAS`). Either in an
    // older document is refused rather than dropped — a dropped weak
    // edge would silently orphan a recommendation, and a dropped
    // adapter record would claim a version carries nothing.
    if document.protocol != INDEX_PROTOCOL
        && document.protocol != EXTRAS_PROTOCOL
        && document
            .installations
            .values()
            .any(|r| r.requires.iter().any(|requirement| requirement.weak) || !r.extras.is_empty())
    {
        return Err(
            "a weak requirer edge and an ecosystem adapter record require application index8"
                .into(),
        );
    }
    if document.protocol != INDEX_PROTOCOL
        && document.installations.values().any(|r| {
            r.system_launcher
                || r.launchers
                    .iter()
                    .any(|launcher| !launcher.env.is_empty() || launcher.system_launcher)
        })
    {
        return Err(
            "launcher environment overrides and system_launcher require application index9".into(),
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use vibe_core::manifest::LauncherKind;

    fn base_index() -> Index {
        let mut index = Index::default();
        let pkg = PackageCoordinate {
            group: "org.example".into(),
            name: "demo".into(),
            version: "1.0.0".into(),
        };
        let key = pkg.key();
        index.installations.insert(
            key.clone(),
            Installation {
                content_hash: None,
                source_evidence: None,
                secret_origins: Default::default(),
                configuration: None,
                pending: None,
                slot: "demo".into(),
                package: pkg,
                option: "linux-zip".into(),
                platform: "linux".into(),
                arch: "x86_64".into(),
                method: Method::Zip,
                location: Location::Owned {
                    library: "default".into(),
                    directory: "apps/demo/org.example.demo@1.0.0".into(),
                },
                portable: true,
                system_launcher: None,
                launchers: vec![LauncherDecl {
                    id: "main".into(),
                    name: "Demo".into(),
                    executable: "$app_bin/demo".into(),
                    kind: Some(LauncherKind::Command),
                    terminal: Some(false),
                    default: true,
                    menu: Some(false),
                    ..LauncherDecl::default()
                }],
                public_commands: Vec::new(),
                path_dirs: Vec::new(),
                version_file: Vec::new(),
                template: None,
                migrations: Vec::new(),
                migrated: Vec::new(),
                extras: Vec::new(),
                commands: AuthoredCommands::default(),
                features: Vec::new(),
                parameters: Default::default(),
                license: None,
                icon: None,
                menu: ApplicationMenu::default(),
                steps: Vec::new(),
                lifecycle: Lifecycle::default(),
            },
        );
        index
            .slots
            .insert("demo".into(), SlotState::with_default(Some(key)));
        index
    }

    #[test]
    #[specmark::spec(
        verifies = "spec://org.vibevm.core/vibevm/common/PROP-059#proxy-index-upgrade"
    )]
    fn index_keeps_protocol_8_or_lower_when_no_launcher_env_or_system_launcher_is_set() {
        let mut index = base_index();
        assert_eq!(index.minimum_reader(), 3);
        assert_eq!(index.to_wire().protocol, "vibe-user-applications/3");

        // Explicit `Some(false)` does NOT force `/9`.
        {
            let record = index.installations.values_mut().next().unwrap();
            record.system_launcher = Some(false);
            record.launchers[0].system_launcher = Some(false);
        }
        assert_eq!(index.minimum_reader(), 3);
        assert_eq!(index.to_wire().protocol, "vibe-user-applications/3");

        // A `/8` fact (extras record) stays at `/8`, never bumps to `/9`.
        index
            .installations
            .values_mut()
            .next()
            .unwrap()
            .extras
            .push(ExtrasRecord {
                id: "npm".into(),
                applied: vec!["tool@1".into()],
                applied_at: None,
                applied_outcome: Some(ExtrasResult::Done),
                observed: Vec::new(),
                observed_at: None,
                observed_outcome: None,
            });
        assert_eq!(index.minimum_reader(), 8);
        let doc = index.to_wire();
        assert_eq!(doc.protocol, "vibe-user-applications/8");
        let json = serde_json::to_vec(&doc).unwrap();
        let (parsed, proto) = Index::parse_with_protocol(&json).unwrap();
        assert_eq!(proto, 8);
        assert_eq!(parsed.minimum_reader(), 8);
    }

    #[test]
    #[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime")]
    fn index_upgrades_to_protocol_9_and_round_trips_launcher_env_and_system_launcher() {
        enum Trigger {
            InstallationSystemLauncher,
            LauncherSystemLauncher,
            LauncherEnv,
        }

        for trigger in [
            Trigger::InstallationSystemLauncher,
            Trigger::LauncherSystemLauncher,
            Trigger::LauncherEnv,
        ] {
            let mut index = base_index();
            let record = index.installations.values_mut().next().unwrap();
            match trigger {
                Trigger::InstallationSystemLauncher => {
                    record.system_launcher = Some(true);
                }
                Trigger::LauncherSystemLauncher => {
                    record.launchers[0].system_launcher = Some(true);
                }
                Trigger::LauncherEnv => {
                    record.launchers[0]
                        .env
                        .insert("DEMO_HOME".into(), "$app_root".into());
                }
            }
            assert_eq!(index.minimum_reader(), 9);
            let doc = index.to_wire();
            assert_eq!(doc.protocol, "vibe-user-applications/9");
            let json = serde_json::to_vec(&doc).unwrap();
            let (parsed, proto) = Index::parse_with_protocol(&json).unwrap();
            assert_eq!(proto, 9);
            assert_eq!(parsed, index);

            // Forging protocol `/8` with `/9` facts MUST be refused, never silently dropped.
            let mut forged = doc;
            forged.protocol = "vibe-user-applications/8".into();
            assert!(
                Index::from_wire(forged)
                    .unwrap_err()
                    .contains("application index9")
            );
        }
    }
}
