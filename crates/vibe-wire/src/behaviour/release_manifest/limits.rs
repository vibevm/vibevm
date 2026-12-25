/// Independent parser limit for a bundle manifest or platform fragment.
pub const DISTRIBUTION_MANIFEST_MAX_BYTES: u64 = 4 * 1024 * 1024;
/// Independent parser limit for the five-platform aggregate manifest.
pub const DISTRIBUTION_AGGREGATE_MANIFEST_MAX_BYTES: u64 = 4 * 1024 * 1024;
/// Maximum declared size of each executable carried inside a bundle.
pub const DISTRIBUTION_COMPONENT_MAX_BYTES: u64 = 512 * 1024 * 1024;
/// Maximum declared size of the raw bootstrap executable release asset.
pub const DISTRIBUTION_BOOTSTRAP_MAX_BYTES: u64 = 512 * 1024 * 1024;
/// Maximum compressed size of the canonical source snapshot inside a bundle.
pub const DISTRIBUTION_SOURCE_ARCHIVE_MAX_BYTES: u64 = 1024 * 1024 * 1024;
/// Maximum total expanded bytes accepted from the tracked source snapshot.
pub const DISTRIBUTION_SOURCE_EXPANDED_MAX_BYTES: u64 = 4 * 1024 * 1024 * 1024;
/// Maximum regular-file count accepted from the tracked source snapshot.
pub const DISTRIBUTION_SOURCE_MAX_FILES: u64 = 200_000;
/// Maximum materialized files plus unique implicit directories in source/.
pub const DISTRIBUTION_SOURCE_MAX_MATERIALIZED_ENTRIES: u64 = 400_000;
/// Maximum slash-separated component count for one tracked source path.
pub const DISTRIBUTION_SOURCE_MAX_DEPTH: usize = 256;
/// Maximum UTF-8 bytes in one canonical (ASCII-only) tracked source path.
pub const DISTRIBUTION_SOURCE_MAX_PATH_BYTES: usize = 4096;
/// Stay strictly below GitHub Releases' 2 GiB per-file ceiling.
pub const DISTRIBUTION_BUNDLE_MAX_BYTES: u64 = 2 * 1024 * 1024 * 1024 - 1;
