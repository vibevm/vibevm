use super::*;
use clap::Parser;

fn args() -> InitArgs {
    match crate::cli::Cli::try_parse_from(["vibe", "init"])
        .unwrap()
        .command
    {
        crate::cli::Command::Init(args) => args,
        _ => panic!("init parser returned another command"),
    }
}

fn fields() -> ProjectFields {
    ProjectFields {
        name: "sample".into(),
        version: "1.2.3".into(),
        authors: vec!["A \"Writer\"".into()],
        license: "Proprietary".into(),
        description: "Text with \"quotes\"\nand a newline".into(),
        format: "normal".into(),
        spec_format: None,
        materialization: None,
    }
}

struct FakeIdentity {
    group_default: Option<String>,
    events: Vec<&'static str>,
    group: &'static str,
    name: &'static str,
    role: InitType,
    cancel_at: Option<&'static str>,
}

impl FakeIdentity {
    fn visit(&mut self, event: &'static str) -> Result<()> {
        self.events.push(event);
        if self.cancel_at == Some(event) {
            bail!("cancelled {event}");
        }
        Ok(())
    }
}

impl IdentityDialogue for FakeIdentity {
    fn introduction(&mut self) {
        self.events.push("introduction");
    }
    fn group(&mut self, default: &str) -> Result<String> {
        self.visit("group")?;
        self.group_default = Some(default.to_owned());
        Ok(self.group.into())
    }
    fn name(&mut self, default: &str) -> Result<String> {
        self.visit("name")?;
        Ok(if self.name.is_empty() {
            default
        } else {
            self.name
        }
        .into())
    }
    fn role(&mut self) -> Result<InitType> {
        self.visit("role")?;
        Ok(self.role)
    }
}

fn dialogue() -> FakeIdentity {
    FakeIdentity {
        group_default: None,
        events: vec![],
        group: "org.example",
        name: "package-name",
        role: InitType::Package,
        cancel_at: None,
    }
}

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-086#INIT-GROUP-PRECEDENCE")]
fn foundation_init_dialogue_prefill_and_override() {
    let mut dialogue = dialogue();
    let (role, selected, group) =
        collect_identity(&args(), fields(), "local.sample", &mut dialogue).unwrap();
    assert_eq!(dialogue.events, ["introduction", "group", "name", "role"]);
    assert_eq!(dialogue.group_default.as_deref(), Some("local.sample"));
    assert_eq!(role, InitType::Package);
    assert_eq!(group, "org.example");
    assert_eq!(selected.name, "package-name");
    assert_eq!(selected.version, "0.1.0");
    let manifest = new_manifest(
        &args(),
        role,
        Some(&group),
        PackageKind::Tool,
        &selected,
        None,
    )
    .unwrap();
    assert_eq!(manifest.require_package().unwrap().name, "package-name");
}

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-086#INIT-GROUP-PRECEDENCE")]
fn foundation_init_dialogue_supplied_identity_skips_questions() {
    let mut args = args();
    args.group = Some("org.supplied".into());
    args.name = Some("supplied-name".into());
    args.init_type = Some(InitType::Package);
    args.version = Some("2.3.4".into());
    let fields = prompts::project_fields_from_args(&args, "directory", &UserConfig::default());
    let mut dialogue = dialogue();
    let (_, selected, group) = collect_identity(&args, fields, "", &mut dialogue).unwrap();
    assert_eq!(dialogue.events, ["introduction"]);
    assert!(dialogue.group_default.is_none());
    assert_eq!(group, "org.supplied");
    assert_eq!(selected.name, "supplied-name");
    assert_eq!(selected.version, "2.3.4");
}

#[test]
fn invalid_group_and_cancel_stop_later_identity_questions() {
    let mut invalid = dialogue();
    invalid.group = "invalid";
    assert!(collect_identity(&args(), fields(), "local.sample", &mut invalid).is_err());
    assert_eq!(invalid.events, ["introduction", "group"]);
    for (cancel, expected) in [
        ("group", vec!["introduction", "group"]),
        ("name", vec!["introduction", "group", "name"]),
        ("role", vec!["introduction", "group", "name", "role"]),
    ] {
        let mut cancelled = dialogue();
        cancelled.cancel_at = Some(cancel);
        assert!(collect_identity(&args(), fields(), "local.sample", &mut cancelled).is_err());
        assert_eq!(cancelled.events, expected);
    }
}

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-086#INIT-MINUTE-ZERO")]
fn foundation_init_dialogue_fresh_names_and_legacy_manifest() {
    let mut project = dialogue();
    project.role = InitType::Project;
    project.name = "My project";
    assert!(collect_identity(&args(), fields(), "local.sample", &mut project).is_err());
    project.name = "";
    let (_, selected, _) =
        collect_identity(&args(), fields(), "local.sample", &mut project).unwrap();
    assert_eq!(selected.name, "sample");
    let legacy =
        Manifest::parse_str("[project]\nname = \"My project\"\nversion = \"0.0.1\"").unwrap();
    assert_eq!(existing(&args(), legacy).unwrap().fields.name, "My project");
    for name in ["My project", "-package", "package-", "package--name"] {
        let mut package = dialogue();
        package.name = name;
        assert!(collect_identity(&args(), fields(), "local.sample", &mut package).is_err());
    }
}

fn fixture_manifest(role: InitType, kind: PackageKind) -> Manifest {
    new_manifest(&args(), role, Some("org.example"), kind, &fields(), None).unwrap()
}

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-088#INIT-FROM-FLOW")]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-024#MANIFEST-ROLES-ARE-EQUIPOTENT")]
fn from_flow_allows_interactive_package_with_process_parity() {
    let root = tempfile::tempdir().unwrap();
    let mut args = args();
    args.path = Some(root.path().into());
    args.from_flow = Some("org.demo/starter".into());
    let (role, selected, group) =
        collect_identity(&args, fields(), "local.sample", &mut dialogue()).unwrap();
    assert_eq!(role, InitType::Package);
    let mut manifest = new_manifest(
        &args,
        role,
        Some(&group),
        PackageKind::Tool,
        &selected,
        None,
    )
    .unwrap();
    assert!(manifest.set_default_process(Some("desk".into())));
    assert_eq!(manifest.default_process(), Some("desk"));
    assert_eq!(
        manifest.require_package().unwrap().process.as_deref(),
        Some("desk")
    );
    assert_eq!(root.path().read_dir().unwrap().count(), 0);
}

#[test]
fn declaration_only_package_kinds_roundtrip_as_root_consumers() {
    for kind in [
        PackageKind::Tool,
        PackageKind::Flow,
        PackageKind::Feat,
        PackageKind::Stack,
        PackageKind::Lang,
        PackageKind::Doc,
        PackageKind::App,
        PackageKind::Mcp,
        PackageKind::Remap,
        PackageKind::Repo,
    ] {
        let manifest = fixture_manifest(InitType::Package, kind);
        let roundtrip = Manifest::parse_str(&toml::to_string_pretty(&manifest).unwrap()).unwrap();
        roundtrip.validate().unwrap();
        assert!(roundtrip.project.is_none());
        let package = roundtrip.package.unwrap();
        assert_eq!(package.kind, kind);
        assert_eq!(package.epoch, Some(1));
        assert_eq!(
            package.description.as_deref(),
            Some(fields().description.as_str())
        );
        assert!(roundtrip.boot_snippet.is_none());
    }
}

#[test]
fn row_requiring_kinds_get_the_placeholder_rows_their_validators_ask_for() {
    let mcp = fixture_manifest(InitType::Package, PackageKind::Mcp);
    assert_eq!(mcp.mcp_servers.len(), 1);
    assert_eq!(mcp.mcp_servers[0].binary.as_deref(), Some("sample"));
    assert_eq!(mcp.binaries[0].name, "sample");
    let remap = fixture_manifest(InitType::Package, PackageKind::Remap);
    let [row] = remap.remap.rows.as_slice() else {
        panic!("one remap row, got {:?}", remap.remap.rows);
    };
    assert_eq!(row.prefix.as_deref(), Some("https://example.org/"));
    assert_eq!(row.url.as_deref(), Some("https://mirror.example.org/"));
}

#[test]
fn project_group_and_version_are_preserved_by_typed_factory() {
    let manifest = fixture_manifest(InitType::Project, PackageKind::Tool);
    let roundtrip = Manifest::parse_str(&toml::to_string_pretty(&manifest).unwrap()).unwrap();
    assert!(roundtrip.package.is_none());
    let project = roundtrip.project.unwrap();
    assert_eq!(project.group.unwrap().as_str(), "org.example");
    assert_eq!(project.version, "1.2.3");
    assert_eq!(project.epoch, Some(1));
    assert_eq!(project.license.as_deref(), Some("Proprietary"));
    assert_eq!(
        project.description.as_deref(),
        Some(fields().description.as_str())
    );
    assert_eq!(
        project.format,
        Some(vibe_core::manifest::PackageFormat::Normal)
    );
}

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-024#MANIFEST-ROLES-ARE-EQUIPOTENT")]
fn init_accepts_all_three_formats_for_both_project_and_package() {
    let mut custom = fields();
    custom.format = "simple".into();
    custom.spec_format = Some("markdown".into());
    custom.materialization = Some("hardlink".into());
    validate_fields(&custom, true).unwrap();
    for role in [InitType::Project, InitType::Package] {
        let manifest = new_manifest(
            &args(),
            role,
            Some("org.example"),
            PackageKind::Feat,
            &custom,
            None,
        )
        .unwrap();
        let roundtrip = Manifest::parse_str(&toml::to_string_pretty(&manifest).unwrap()).unwrap();
        roundtrip.validate().unwrap();
        assert_eq!(
            roundtrip.format(),
            Some(vibe_core::manifest::PackageFormat::Simple)
        );
        assert_eq!(
            roundtrip.consumer_node().unwrap().spec_format,
            Some(vibe_core::manifest::SpecFormat::Markdown)
        );
        assert_eq!(
            roundtrip.materialization(),
            Some(vibe_core::manifest::Materialization::Hardlink)
        );
    }
    let mut bad_sf = custom.clone();
    bad_sf.spec_format = Some("yaml".into());
    assert!(validate_fields(&bad_sf, true).is_err());
    let mut bad_mat = custom;
    bad_mat.materialization = Some("symlink".into());
    assert!(validate_fields(&bad_mat, true).is_err());
}
