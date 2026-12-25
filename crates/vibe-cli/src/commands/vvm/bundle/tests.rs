use std::cell::RefCell;
use std::collections::BTreeSet;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use vibe_core::progress::ProgressTask;
use vibe_publish::release_manifest::{
    AggregateDistributionManifest, BundleDistributionManifest, DISTRIBUTION_MANIFEST_FILENAME,
    DISTRIBUTION_SOURCE_ARCHIVE_FILENAME, DistributionAsset, DistributionComponent,
    DistributionComponentName, DistributionSourceArchive, PlatformDistributionFragment,
    SUPPORTED_DISTRIBUTION_TARGETS,
};
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use super::archive::install_bundle;
use super::{
    Downloader, activate_install, bootstrap_with_downloader, current_target,
    install_release_version, move_to_newest_release,
};
use crate::cli::VvmBootstrapArgs;
use crate::commands::vvm::VvmEnv;
use crate::commands::vvm::env::{EnvPersister, Persisted};
use crate::commands::vvm::model::{InstallRecord, Kind, Origin, VersionId};
use crate::commands::vvm::store::{
    APP_PROXY_BINARY_NAME, BINARY_NAME, INDEX_BINARY_NAME, JSONSLUG_BINARY_NAME,
    VIBEMUX_BINARY_NAME, VWT_BINARY_NAME, VersionStore,
};

const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";
const TREE: &str = "89abcdef0123456789abcdef0123456789abcdef";

fn digest(bytes: &[u8]) -> String {
    format!("sha256:{:x}", Sha256::digest(bytes))
}

fn zip_bytes(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default();
    for (name, bytes) in entries {
        writer.start_file(*name, options).unwrap();
        writer.write_all(bytes).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

fn source_zip(extra: Option<(&str, &[u8])>) -> Vec<u8> {
    let mut entries = vec![
        ("Cargo.toml", b"[workspace]\n".as_slice()),
        (
            "crates/vibe-cli/Cargo.toml",
            b"[package]\nname='vibe-cli'\n".as_slice(),
        ),
    ];
    if let Some(extra) = extra {
        entries.push(extra);
    }
    zip_bytes(&entries)
}

fn symlink_source_zip() -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default();
    writer.start_file("Cargo.toml", options).unwrap();
    writer.write_all(b"[workspace]\n").unwrap();
    writer
        .start_file("crates/vibe-cli/Cargo.toml", options)
        .unwrap();
    writer.write_all(b"[package]\nname='vibe-cli'\n").unwrap();
    writer
        .add_symlink("source-link", "Cargo.toml", options)
        .unwrap();
    writer.finish().unwrap().into_inner()
}

struct Fixture {
    path: PathBuf,
    manifest: BundleDistributionManifest,
    asset: DistributionAsset,
}

fn write_bundle(
    root: &Path,
    actual_vibe: &[u8],
    declared_vibe: &[u8],
    source: &[u8],
    extra_outer: bool,
) -> Fixture {
    write_versioned_bundle(
        root,
        semver::Version::new(1, 0, 0),
        actual_vibe,
        declared_vibe,
        source,
        extra_outer,
    )
}

/// A published bundle under an arbitrary release number. Two bundles of the
/// SAME version with different payloads are the rebuilt-release case, so the
/// local file is named by its own digest while the release asset name — the
/// one the download URL is built from — stays the canonical per-version one.
fn write_versioned_bundle(
    root: &Path,
    version: semver::Version,
    actual_vibe: &[u8],
    declared_vibe: &[u8],
    source: &[u8],
    extra_outer: bool,
) -> Fixture {
    write_component_bundle(
        root,
        version,
        actual_vibe,
        declared_vibe,
        source,
        extra_outer,
        6,
    )
}

fn write_component_bundle(
    root: &Path,
    version: semver::Version,
    actual_vibe: &[u8],
    declared_vibe: &[u8],
    source: &[u8],
    extra_outer: bool,
    component_count: usize,
) -> Fixture {
    let members = [
        (
            DistributionComponentName::Vibe,
            BINARY_NAME,
            declared_vibe,
            actual_vibe,
        ),
        (
            DistributionComponentName::VibeIndex,
            INDEX_BINARY_NAME,
            b"index-binary",
            b"index-binary",
        ),
        (
            DistributionComponentName::VibeAppProxy,
            APP_PROXY_BINARY_NAME,
            b"proxy-binary",
            b"proxy-binary",
        ),
        (
            DistributionComponentName::Vwt,
            VWT_BINARY_NAME,
            b"vwt",
            b"vwt",
        ),
        (
            DistributionComponentName::Jsonslug,
            JSONSLUG_BINARY_NAME,
            b"jsonslug",
            b"jsonslug",
        ),
        (
            DistributionComponentName::Vibemux,
            VIBEMUX_BINARY_NAME,
            b"vibemux",
            b"vibemux",
        ),
    ];
    let members = &members[..component_count];
    let manifest = BundleDistributionManifest::new(
        version.clone(),
        COMMIT,
        current_target().unwrap(),
        members
            .iter()
            .map(|(name, path, declared, _)| DistributionComponent {
                name: name.clone(),
                path: path.to_string(),
                size: declared.len() as u64,
                digest: digest(declared),
            })
            .collect(),
        DistributionSourceArchive {
            path: DISTRIBUTION_SOURCE_ARCHIVE_FILENAME.to_string(),
            size: source.len() as u64,
            digest: digest(source),
            tree_oid: TREE.to_string(),
        },
    )
    .unwrap();
    let manifest_bytes = manifest.to_json_bytes().unwrap();
    let mut entries = vec![
        (DISTRIBUTION_SOURCE_ARCHIVE_FILENAME, source),
        (DISTRIBUTION_MANIFEST_FILENAME, manifest_bytes.as_slice()),
        ("LICENSE.md", b"license".as_slice()),
        ("README.md", b"readme".as_slice()),
    ];
    entries.extend(members.iter().map(|(_, path, _, actual)| (*path, *actual)));
    if extra_outer {
        entries.push(("surprise", b"no"));
    }
    let bundle = zip_bytes(&entries);
    let outer = digest(&bundle);
    let path = root.join(format!("bundle-{version}-{}.zip", &outer[7..15]));
    std::fs::write(&path, &bundle).unwrap();
    let asset = DistributionAsset {
        name: format!("vibevm-{version}-{}.zip", current_target().unwrap()),
        size: bundle.len() as u64,
        digest: outer,
    };
    Fixture {
        path,
        manifest,
        asset,
    }
}

fn platform_bundle(
    target: &str,
    version: &semver::Version,
    source_archive: &DistributionSourceArchive,
) -> BundleDistributionManifest {
    let windows = target == "x86_64-pc-windows-msvc";
    BundleDistributionManifest::new(
        version.clone(),
        COMMIT,
        target,
        vec![
            DistributionComponent {
                name: DistributionComponentName::Vibe,
                path: if windows { "vibe.exe" } else { "vibe" }.to_string(),
                size: 1,
                digest: digest(b"v"),
            },
            DistributionComponent {
                name: DistributionComponentName::VibeAppProxy,
                path: if windows {
                    "vibe-app-proxy.exe"
                } else {
                    "vibe-app-proxy"
                }
                .to_string(),
                size: 1,
                digest: digest(b"p"),
            },
            DistributionComponent {
                name: DistributionComponentName::VibeIndex,
                path: if windows {
                    "vibe-index.exe"
                } else {
                    "vibe-index"
                }
                .to_string(),
                size: 1,
                digest: digest(b"i"),
            },
        ],
        source_archive.clone(),
    )
    .unwrap()
}

fn aggregate_for(fixture: &Fixture) -> AggregateDistributionManifest {
    let version = semver::Version::parse(&fixture.manifest.version).unwrap();
    let platforms = SUPPORTED_DISTRIBUTION_TARGETS
        .iter()
        .map(|target| {
            let (bundle, asset) = if *target == current_target().unwrap() {
                (fixture.manifest.clone(), fixture.asset.clone())
            } else {
                (
                    platform_bundle(target, &version, &fixture.manifest.source_archive),
                    DistributionAsset {
                        name: format!("vibevm-{version}-{target}.zip"),
                        size: 1,
                        digest: digest(b"x"),
                    },
                )
            };
            let vibe = bundle
                .components
                .iter()
                .find(|component| component.name == DistributionComponentName::Vibe)
                .unwrap();
            let bootstrap = DistributionAsset {
                name: format!(
                    "vibe-bootstrap-{target}{}",
                    if target.contains("windows") {
                        ".exe"
                    } else {
                        ""
                    }
                ),
                size: vibe.size,
                digest: vibe.digest.clone(),
            };
            PlatformDistributionFragment::new(asset, bootstrap, bundle).unwrap()
        })
        .collect();
    AggregateDistributionManifest::from_platforms(platforms).unwrap()
}

/// These release servers carry no px companion asset: its request is a 404,
/// as on a release published before px was (PROP-019 `#companion-tools`).
fn refuse_px(url: &str) -> anyhow::Result<()> {
    let path = url.split('?').next().unwrap_or(url);
    if path
        .rsplit('/')
        .next()
        .is_some_and(|name| name.starts_with("px-"))
    {
        anyhow::bail!("`{path}` answered 404");
    }
    Ok(())
}

struct LocalDownloader {
    bundle: PathBuf,
    urls: RefCell<Vec<String>>,
}

impl Downloader for LocalDownloader {
    fn download(
        &self,
        url: &str,
        destination: &Path,
        maximum_bytes: u64,
        expected_bytes: Option<u64>,
        progress: &ProgressTask,
    ) -> anyhow::Result<()> {
        self.urls.borrow_mut().push(url.to_string());
        refuse_px(url)?;
        if let Some(parent) = destination.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let copied = std::fs::copy(&self.bundle, destination)?;
        assert!(copied <= maximum_bytes);
        progress.set_progress(copied, expected_bytes, "bytes");
        Ok(())
    }
}

struct ReleaseDownloader {
    aggregate: PathBuf,
    bundle: PathBuf,
    urls: RefCell<Vec<String>>,
}

impl Downloader for ReleaseDownloader {
    fn download(
        &self,
        url: &str,
        destination: &Path,
        maximum_bytes: u64,
        expected_bytes: Option<u64>,
        progress: &ProgressTask,
    ) -> anyhow::Result<()> {
        self.urls.borrow_mut().push(url.to_string());
        refuse_px(url)?;
        if let Some(parent) = destination.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let source = if url
            .split('?')
            .next()
            .is_some_and(|url| url.ends_with("/DISTRIBUTIONS.json"))
        {
            &self.aggregate
        } else {
            &self.bundle
        };
        let copied = std::fs::copy(source, destination)?;
        assert!(copied <= maximum_bytes);
        progress.set_progress(copied, expected_bytes, "bytes");
        Ok(())
    }
}

fn quiet() -> crate::output::Context {
    crate::output::Context::from_flags(true, false, None, true, crate::cli::AgentModeArg::Auto)
}

fn active_selector(store: &VersionStore) -> String {
    store.active().unwrap().unwrap().selector().to_string()
}

fn write_test_executable(path: &Path, bytes: &[u8]) {
    std::fs::write(path, bytes).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut permissions = std::fs::metadata(path).unwrap().permissions();
        permissions.set_mode(0o755);
        std::fs::set_permissions(path, permissions).unwrap();
    }
}

struct FakePersister {
    fail_path: bool,
    fail_home: bool,
    homes: RefCell<Vec<PathBuf>>,
    paths: RefCell<Vec<PathBuf>>,
}

impl FakePersister {
    fn new(fail_path: bool) -> Self {
        Self {
            fail_path,
            fail_home: false,
            homes: RefCell::new(Vec::new()),
            paths: RefCell::new(Vec::new()),
        }
    }

    fn home_failure() -> Self {
        Self {
            fail_path: false,
            fail_home: true,
            homes: RefCell::new(Vec::new()),
            paths: RefCell::new(Vec::new()),
        }
    }
}

impl EnvPersister for FakePersister {
    fn set_install_root(&self, _root: &Path) -> anyhow::Result<Persisted> {
        Ok(Persisted::Unchanged)
    }

    fn set_vibevm_home(&self, home: &Path) -> anyhow::Result<Persisted> {
        self.homes.borrow_mut().push(home.to_path_buf());
        if self.fail_home {
            anyhow::bail!("injected advisory HOME persistence failure");
        }
        Ok(Persisted::Changed)
    }

    fn ensure_on_path(&self, path: &Path) -> anyhow::Result<Persisted> {
        self.paths.borrow_mut().push(path.to_path_buf());
        if self.fail_path {
            anyhow::bail!("injected PATH persistence failure");
        }
        Ok(Persisted::Changed)
    }

    fn activation_hint(&self) -> String {
        "test activation".into()
    }
}

#[path = "network_tests.rs"]
mod network_tests;

#[path = "tests/release.rs"]
mod release_tests;

#[cfg(test)]
#[path = "tests/companions.rs"]
mod companion_tests;

#[path = "integrity_tests.rs"]
mod integrity_tests;

#[path = "tests/drops.rs"]
mod drop_tests;
