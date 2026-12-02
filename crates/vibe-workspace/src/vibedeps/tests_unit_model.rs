//! A Markdown slot refuses spec documents that use the PROP-078 unit model.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-078#MARKDOWN-FORM-UNSUPPORTED");

use super::*;
use std::fs;
use std::path::Path;
use tempfile::TempDir;
use vibe_core::manifest::SpecFormat;
use vibe_core::{ContentHash, Group};

fn version(value: &str) -> semver::Version {
    semver::Version::parse(value).unwrap()
}

fn group(value: &str) -> Group {
    Group::parse(value).unwrap()
}

fn source_hash() -> ContentHash {
    ContentHash::parse("sha256:1111111111111111111111111111111111111111111111111111111111111111")
        .unwrap()
}

fn write(root: &Path, rel: impl AsRef<Path>, body: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
}

fn check_slot_formats(source: &Path, name: &str, relative: &Path, error_path: &Path, xml: &str) {
    let derive = |workspace: &Path, format| {
        materialise_with_spec_format(
            workspace,
            &group("org.example"),
            name,
            &version("1.0.0"),
            source,
            CopyMode::Copy,
            format,
            &source_hash(),
        )
    };
    let markdown = TempDir::new().unwrap();
    let error = derive(markdown.path(), SpecFormat::Markdown).unwrap_err();
    let message = error.to_string();
    assert!(message.contains("unsupported-target-format"), "{message}");
    assert!(
        message.contains(&error_path.display().to_string()),
        "{message}"
    );
    assert!(
        matches!(error, WorkspaceError::SpecMaterialization { path, .. } if path == error_path)
    );

    let workspace = TempDir::new().unwrap();
    derive(workspace.path(), SpecFormat::Xml).unwrap();
    let slot = slot_abs_path(
        workspace.path(),
        &group("org.example"),
        name,
        &version("1.0.0"),
    );
    assert_eq!(fs::read(slot.join(relative)).unwrap(), xml.as_bytes());
}

#[test]
fn a_markdown_slot_refuses_a_spec_with_a_kind() {
    let source = TempDir::new().unwrap();
    let relative = crate::layout_paths::specs_path("session.xml");
    write(source.path(), &relative, KINDED);
    check_slot_formats(
        source.path(),
        "kinded",
        &relative,
        &source.path().join(&relative),
        KINDED,
    );
}

#[test]
fn a_markdown_slot_refuses_a_declared_spec_with_a_relation() {
    let source = TempDir::new().unwrap();
    let relative = Path::new("spec/related.xml");
    write(source.path(), "vibe.toml", DECLARED_MANIFEST);
    write(source.path(), relative, RELATED);
    check_slot_formats(source.path(), "related", relative, relative, RELATED);
}

const KINDED: &str = concat!(
    "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
    "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
    "  <title id=\"session\">Session</title>\n",
    "  <Idle_timeout title=\"Idle timeout\" kind=\"req\" key=\"Idle timeout\">\n",
    "    <p>The system SHALL end a session after 15 minutes without activity.</p>\n",
    "  </Idle_timeout>\n",
    "</spec>\n",
);

const RELATED: &str = concat!(
    "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
    "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
    "  <title id=\"remember-me\">Remember me</title>\n",
    "  <FR-003 title=\"FR-003\">\n",
    "    <relates verb=\"refines\" ref=\"spec://org.acme/session-policy/openspec/session#Idle_timeout\"/>\n",
    "    <p>System MUST keep a remembered session for at most 30 days.</p>\n",
    "  </FR-003>\n",
    "</spec>\n",
);

const DECLARED_MANIFEST: &str = "[package]\ngroup='org.example'\nname='related'\nversion='1.0.0'\nkind='flow'\n[[package.sources]]\nfile='spec/related.xml'\nmedia='application/xml'\ninterpretation='vibe-spec'\nrole='spec'\nloading='scan'\n";
