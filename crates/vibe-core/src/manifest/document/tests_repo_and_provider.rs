specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-097#REPO-PROVIDER-PACKAGES");
use super::Manifest;

const PACKAGE: &str =
    "[package]\ngroup='org.example'\nname='store'\nversion='1.0.0'\nkind='repo'\n";
const ROW: &str = "[[repository]]\nalias='example'\ntype='localdir'\nurl='./pkgs'\n";
const DECL: &str = "[[package_provider]]\nid='arcade'\ntitle='Arcade'\nnamespace_group='org.arcade'\nprotocol='vibe-pkg-provider/1'\n[package_provider.transport]\nkind='cli'\nlauncher='main'\n";
const OPTION: &str = r#"[[installer_options]]
id='linux'
name='Linux'
platform='linux'
platform_name='Linux'
arch='x86_64'
[installer_options.installation]
type='shell'
app_root='/opt/demo'
install='install'
force_install='install'
uninstall='uninstall'
force_uninstall='uninstall'
[[installer_options.launchers]]
id='main'
name='Arcade'
executable='bin/arcade'
kind='command'
"#;
fn app() -> String {
    PACKAGE.replace("'repo'", "'app'") + "[application]\nid='arcade'\n"
}
#[test]
fn repo_only_admits_three_declared_tables_even_when_others_are_empty() {
    let good = format!("{PACKAGE}[compatibility]\n{ROW}");
    let m = Manifest::parse_str(&good).unwrap();
    assert_eq!(
        m,
        Manifest::parse_str(&toml::to_string(&m).unwrap()).unwrap()
    );
    for key in [
        "project",
        "workspace",
        "requires",
        "requires_any",
        "recommends",
        "suggests",
        "features",
        "boot_snippet",
        "skill",
        "mcp_server",
        "binary",
        "extension",
        "mechanism",
        "application",
        "installer_options",
        "package_provider",
        "remap",
        "documents",
        "compile",
        "processes",
        "bootstrap",
        "registry",
        "mirror",
        "override",
        "policy",
        "source_policy",
        "install",
        "target",
        "boot",
        "i18n",
        "origin",
        "linking",
    ] {
        assert!(
            Manifest::parse_str(&format!("{good}\n[{key}]\n")).is_err(),
            "accepted {key}"
        );
    }
    assert!(Manifest::parse_str(PACKAGE).is_err());
    assert!(Manifest::parse_str(&good.replace("'repo'", "'tool'")).is_err());
    assert!(Manifest::parse_str(&good.replace("'localdir'", "'provider'")).is_err());
    assert!(Manifest::parse_str(&(good + ROW)).is_err());
}
#[test]
fn spot_access_file_is_a_portable_filename_only_on_nonraw_spot() {
    let input = format!(
        "{PACKAGE}[[repository]]\nalias='arcade'\ntype='spot'\naccess_file='access.json'\n"
    );
    assert!(Manifest::parse_str(&input).is_ok());
    for path in [
        "",
        ".",
        "..",
        "../access",
        "d/access",
        "/access",
        "C:\\access",
        "d\\access",
        "NUL",
    ] {
        assert!(
            Manifest::parse_str(&input.replace("access.json", path)).is_err(),
            "accepted {path}"
        );
    }
    assert!(Manifest::parse_str(&(input.clone() + "carrier='raw'\n")).is_err());
    assert!(Manifest::parse_str(&input.replace("'spot'", "'monorepo'")).is_err());
}
#[test]
fn provider_ids_namespace_protocol_and_every_platform_launcher_are_checked() {
    let input = app() + OPTION + DECL;
    let m = Manifest::parse_str(&input).unwrap();
    assert_eq!(
        m,
        Manifest::parse_str(&toml::to_string(&m).unwrap()).unwrap()
    );
    for id in [
        "default",
        "vibespecs",
        "spot",
        "tg",
        "git",
        "http",
        "https",
        "file",
        "repo",
        "flow",
        "a",
        "1bad",
        "bad-",
        "Bad",
        "with.dot",
        "more-than-thirty-two-characters-here",
    ] {
        assert!(
            Manifest::parse_str(&input.replace("id='arcade'\ntitle", &format!("id='{id}'\ntitle")))
                .is_err(),
            "accepted {id}"
        );
    }
    for namespace in ["org.vibevm", "org.vibevm.foo"] {
        let reserved = input.replace("org.arcade", namespace);
        assert!(Manifest::parse_str(&reserved).is_err());
        assert!(Manifest::parse_str(&reserved.replace("org.example", "org.vibevm.core")).is_ok());
    }
    for bad in [
        input.replace("/1'", "/2'"),
        input.replace("launcher='main'", "launcher='other'"),
        input.replace("kind='command'", "kind='gui'"),
        app()
            + OPTION
            + &OPTION
                .replace("id='linux'", "id='windows'")
                .replace("kind='command'", "kind='gui'")
            + DECL,
        input.clone() + DECL,
        PACKAGE.replace("'repo'", "'tool'") + DECL,
        PACKAGE.replace("'repo'", "'app'") + DECL,
    ] {
        assert!(Manifest::parse_str(&bad).is_err());
    }
}
#[test]
fn reserved_transports_roundtrip_without_execution() {
    for transport in [
        "kind='http'\nurl='https://example.invalid'",
        "kind='grpc'\nendpoint='localhost:1'",
    ] {
        let input = app() + OPTION + &DECL.replace("kind='cli'\nlauncher='main'", transport);
        let m = Manifest::parse_str(&input).unwrap();
        assert_eq!(
            m,
            Manifest::parse_str(&toml::to_string(&m).unwrap()).unwrap()
        );
    }
}
