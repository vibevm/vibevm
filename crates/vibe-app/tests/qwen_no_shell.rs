//! The active package owns the Windows Node adapter; no supplier runtime is executed here.
use std::path::Path;

use vibe_app::{InstallChoice, select_option};
use vibe_core::manifest::{ArchiveFormatDecl, Manifest, StepKind};

#[test]
fn active_qwen_windows_uses_verified_archive_and_owned_node_adapter() {
    let manifest = Manifest::parse_str(include_str!(
        "../../../vibevm/vibepacks/org.vibevm.qwen/qwen-code/v0.28.8/vibe.toml"
    ))
    .unwrap();
    let package = manifest.package.as_ref().unwrap();
    assert_eq!(package.name, "qwen-code");
    assert_eq!(package.group.to_string(), "org.vibevm.qwen");
    assert_eq!(package.version.to_string(), "0.28.8");

    let choice = InstallChoice {
        platform: Some("windows".into()),
        arch: Some("x86_64".into()),
        installer: None,
    };
    let selected = select_option(&manifest.installer_options, &choice, None).unwrap();
    assert_eq!(selected.id, "windows-x64");
    assert!(selected.installation.is_none());
    assert!(selected.result.as_ref().unwrap().is_owned());
    assert_eq!(selected.steps.len(), 2);
    let StepKind::Archive {
        format,
        source,
        sha256,
        size,
        payload_root,
    } = &selected.steps[0].kind
    else {
        panic!("expected a verified supplier archive, not a shell step");
    };
    assert_eq!(*format, ArchiveFormatDecl::Zip);
    assert_eq!(
        source,
        "https://github.com/QwenLM/qwen-code/releases/download/v0.28.7/qwen-code-win-x64.zip"
    );
    assert_eq!(
        sha256,
        "8204ba391e284643ba949f50726eda35667bd02a53ef094b5475b8b82fa101fe"
    );
    assert_eq!(*size, Some(75_816_170));
    assert_eq!(payload_root.as_deref(), Some(Path::new("qwen-code")));
    assert!(matches!(
        &selected.steps[1].kind,
        StepKind::Copy { from, to }
            if from == Path::new("qwen-standalone-bootstrap.cjs")
                && to == "vibe-qwen-standalone.cjs"
    ));
    assert_eq!(selected.launchers.len(), 1);
    assert_eq!(selected.launchers[0].id, "qwen");
    assert_eq!(selected.launchers[0].executable, "$app_root/node/node.exe");
    assert_eq!(
        selected.launchers[0].args,
        ["$app_root/vibe-qwen-standalone.cjs"]
    );
    assert_eq!(selected.public_commands.len(), 1);
    assert_eq!(selected.public_commands[0].name, "qwen");
    assert_eq!(selected.public_commands[0].launcher, "qwen");

    for arch in ["aarch64", "riscv64"] {
        for installer in [None, Some("windows-x64".into())] {
            assert!(
                select_option(
                    &manifest.installer_options,
                    &InstallChoice {
                        arch: Some(arch.into()),
                        installer,
                        ..choice.clone()
                    },
                    None,
                )
                .is_err()
            );
        }
    }
}
