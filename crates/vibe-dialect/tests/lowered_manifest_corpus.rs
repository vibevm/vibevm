//! The registered format lowered-manifest and its corpus, read by the real
//! reader (PROP-081 #LOWERED-MANIFEST-FORMAT-REGISTRATION).

specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-081#LOWERED-MANIFEST-FORMAT-REGISTRATION"
);

use std::path::{Path, PathBuf};

use vibe_dialect::{LoweredManifest, ManifestError};

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

#[test]
fn the_registry_names_the_format_and_its_corpus() {
    let registry: toml::Table =
        toml::from_str(&read(&repo().join("formats/REGISTRY.toml"))).unwrap();
    let entry = &registry["format"]["lowered-manifest"];
    assert_eq!(entry["epoch"].as_integer(), Some(1));
    assert_eq!(entry["schema"].as_str(), Some("none"));
    assert_eq!(entry["recoverable"].as_bool(), Some(true));
    assert_eq!(entry["foreign_parsers"].as_str(), Some("ours"));
    assert_eq!(entry["unknown_fields"].as_str(), Some("deny"));
    assert_eq!(
        entry["corpus"].as_str(),
        Some("formats/corpora/lowered-manifest/e1")
    );
    assert_eq!(entry["sunset"].as_str(), Some("none"));
}

#[test]
fn the_corpus_is_read_by_the_real_reader() {
    let corpus = repo().join("formats/corpora/lowered-manifest/e1");
    let text = read(&corpus.join("valid/representative.toml"));
    let manifest = LoweredManifest::parse(&text).unwrap();
    assert_eq!(manifest.documents.len(), 2);
    assert_eq!(manifest.to_toml(), text);
    let invalid = |key: &str, reason: &'static str| ManifestError::InvalidValue {
        key: key.to_string(),
        reason,
    };
    for (file, error) in [
        (
            "structural-invalid/unknown-key.toml",
            ManifestError::UnknownKey("document.unit.weight".to_string()),
        ),
        (
            "semantic-gap/change-on-baseline.toml",
            invalid(
                "document.change",
                "must be present exactly when `space` is `change` or `closed`",
            ),
        ),
        (
            "semantic-gap/unsorted-documents.toml",
            invalid(
                "document.path",
                "must be sorted in byte order and occur once",
            ),
        ),
    ] {
        assert_eq!(
            LoweredManifest::parse(&read(&corpus.join(file))),
            Err(error),
            "{file}"
        );
    }
}
