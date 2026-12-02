//! Decompilers for the committed boot artifacts (PROP-036 §2.8, §3).
//!
//! Two pure readers, no filesystem access — the caller hands in the file
//! text:
//!
//! - [`decompile_static`] parses the static lane's on-disk `vibe:static`
//!   open-marker format into its contributions. This is a **dedicated**
//!   decompiler — it is NOT `vibe_spec::decompile()`, which parses the
//!   distinct `vibe:begin`/`vibe:end` compiler format and returns empty on
//!   `STATIC.md` (PROP-036 §2.8).
//! - [`read_index`] parses the generated `INDEX.md` TOML manifest into its
//!   ordered `[[entry]]` list.

specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-036#static-decompile");

use anyhow::{Context, Result};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use specmark::spec;
use thiserror::Error;
use vibe_specdoc::XmlCommentCodecError;

use super::model::{IndexEntry, IndexKind, StaticContribution};

mod embeds;
mod markers;

/// The `origin — path` separator: space, U+2014 em-dash, space
/// (`crates/vibe-workspace/src/boot_artifacts.rs`).
const MARKER_SEP: &str = " \u{2014} ";

/// Failures specific to decompiling the committed static-lane artifact.
#[derive(Debug, Error)]
#[spec(implements = "spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-036#static-decompile")]
pub enum StaticDecompileError {
    /// A complete generated comment used an invalid c1 wire spelling.
    #[error(
        "generated XML comment cannot be decoded: {source} \
         (violates spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-036#static-decompile; \
         fix: regenerate the committed static lane with the current vibe binary)"
    )]
    Codec {
        #[source]
        source: XmlCommentCodecError,
    },
    /// Canonical c1 decoded, but its reserved provenance payload was invalid.
    #[error(
        "malformed generated `vibe:static` provenance at line {line}: {reason}; \
         (violates spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-036#static-decompile; \
         fix: regenerate it as `vibe:static <nonempty origin> — <nonempty path>`)"
    )]
    MalformedGeneratedProvenance { line: usize, reason: &'static str },
    /// Reserved embed controls must form complete, matching occurrences.
    #[error(
        "malformed reserved embed marker at line {line}: {reason}; \
         (violates spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-036#EMBED-SPAN-ATTRIBUTION; \
          fix: correct or regenerate the artifact; quote literal examples in fenced code)"
    )]
    MalformedEmbed { line: usize, reason: String },
    /// Any unclosed comment makes the committed lane structurally ambiguous.
    #[error(
        "unterminated XML comment beginning at line {line}; \
         (violates spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-036#static-decompile; \
         fix: close it with `-->` or regenerate the committed static lane)"
    )]
    UnterminatedXmlComment { line: usize },
}

impl From<XmlCommentCodecError> for StaticDecompileError {
    fn from(source: XmlCommentCodecError) -> Self {
        Self::Codec { source }
    }
}

/// Decompile static-lane text into its ordered contributions (PROP-036 §2.8).
///
/// Each marker opens a region running to the next marker or EOF; the region
/// yields the source `origin` (`group/name` or a host rel-path) and `path`.
/// A region's `bytes` is the exact byte span of its body in the raw text:
/// CRLF counts as two bytes, and a missing final newline counts as none.
/// `lines` counts logical lines in that same body. Nested
/// `<!-- embed: {addr} -->` … `<!-- /embed: {addr} -->` pairs become
/// [`super::model::EmbedSpan`]s with file-relative 1-based line numbers.
#[spec(implements = "spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-036#STATIC-DECOMPILE")]
pub fn decompile_static(
    text: &str,
) -> std::result::Result<Vec<StaticContribution>, StaticDecompileError> {
    let lines: Vec<&str> = text.lines().collect();
    let line_starts: Vec<usize> = std::iter::once(0)
        .chain(text.match_indices('\n').map(|(i, _)| i + 1))
        .take(lines.len())
        .collect();
    let offset = |line: usize| line_starts.get(line).copied().unwrap_or(text.len());
    let fenced = vibe_spec::fenced_code_lines(text);
    let markers = markers::collect(text, &fenced)?;

    let mut out = Vec::with_capacity(markers.len());
    for (order, marker) in markers.iter().enumerate() {
        // Region body: from the line after the marker to the line before the
        // next marker (or EOF).
        let body_start = marker.end_line + 1;
        let body_end = markers
            .get(order + 1)
            .map(|m| m.start_line)
            .unwrap_or(lines.len());
        if body_start > body_end {
            return Err(StaticDecompileError::MalformedGeneratedProvenance {
                line: body_end + 1,
                reason: "static provenance markers must occupy separate logical lines",
            });
        }
        let body = &lines[body_start.min(lines.len())..body_end.min(lines.len())];
        let embeds = embeds::scan(body, body_start, &fenced)?;
        let (body_start, body_end) = (offset(body_start), offset(body_end));
        let bytes = &text.as_bytes()[body_start..body_end];
        let content_sha256 = format!("{:x}", Sha256::digest(bytes));
        out.push(StaticContribution {
            order: order as u64,
            origin: marker.origin.clone(),
            source_path: marker.source_path.clone(),
            bytes: bytes.len() as u64,
            lines: body.len() as u64,
            embeds,
            hash12: content_sha256[..12].to_owned(),
            content_sha256,
            body_start,
            body_end,
        });
    }
    Ok(out)
}

/// The TOML shape of `INDEX.md` (a subset — only the fields the tree needs).
#[derive(Debug, Deserialize)]
struct IndexToml {
    #[serde(rename = "static")]
    static_pointer: Option<String>,
    #[serde(default, rename = "entry")]
    entries: Vec<IndexEntryToml>,
}

/// One `[[entry]]` table of `INDEX.md`.
#[derive(Debug, Deserialize)]
struct IndexEntryToml {
    path: String,
    kind: String,
    #[serde(default)]
    when: Option<String>,
}

/// The parsed `INDEX.md` lane: the `static` pointer and the ordered entries.
pub struct IndexParse {
    pub static_pointer: Option<String>,
    pub entries: Vec<IndexEntry>,
}

/// Read the generated `INDEX.md` TOML into its ordered entry list.
pub fn read_index(text: &str) -> Result<IndexParse> {
    let toml: IndexToml = toml::from_str(text).with_context(|| {
        format!(
            "parsing the generated {} manifest",
            vibe_core::machine_json_path(&vibe_core::layout::current_boot_index())
        )
    })?;
    let entries = toml
        .entries
        .into_iter()
        .enumerate()
        .map(|(order, e)| IndexEntry {
            order: order as u64,
            path: e.path,
            kind: if e.kind == "dynamic" {
                IndexKind::Dynamic
            } else {
                IndexKind::Static
            },
            when: e.when,
        })
        .collect();
    Ok(IndexParse {
        static_pointer: toml.static_pointer,
        entries,
    })
}

/// Map a boot-file path to the `(group, name)` of the package that owns it,
/// or `None` for a host-authored path. A materialised slot path lives under
/// the live layout's deps root (`<deps root>/<group>.<name>/<version>/…`);
/// the second component encodes the package identity.
pub fn slot_package(path: &str) -> Option<(String, String)> {
    // Component-wise strip, so both separator spellings work and the R4
    // flip's two-component root matches in one comparison.
    let rest = std::path::Path::new(path)
        .strip_prefix(vibe_core::layout::current_vibedeps_root())
        .ok()?;
    let rest = rest.to_string_lossy().replace('\\', "/");
    let slot = rest.split('/').next()?;
    // The slot is identity-keyed, `<group>.<name>` (PROP-022 §2.1): the name
    // is a single dot-free LDH label, so the last dot is always the boundary.
    let (group, name) = slot.rsplit_once('.')?;
    Some((group.to_string(), name.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c1(payload: &str) -> String {
        format!(
            "<!-- vibe:c1 {} -->",
            vibe_specdoc::encode_generated_xml_comment(payload)
        )
    }

    /// A materialised slot file on the live layout:
    /// `<deps root>/<slot>/<version>/<tail>`. Built from the layout
    /// module so every fixture here rides the R4 flip unchanged.
    fn slot_file(slot: &str, version: &str, tail: impl AsRef<std::path::Path>) -> String {
        vibe_core::machine_json_path(
            &vibe_core::layout::current_vibedeps_root()
                .join(slot)
                .join(version)
                .join(tail.as_ref()),
        )
    }

    /// A package's boot-lane file inside its slot — the tail a
    /// materialised boot snippet carries.
    fn slot_boot(slot: &str, version: &str, file: &str) -> String {
        slot_file(
            slot,
            version,
            vibe_core::layout::current_specs_root()
                .join(vibe_core::layout::BOOT_DIR)
                .join(file),
        )
    }

    /// A host boot-lane file on the live layout.
    fn host_boot(file: &str) -> String {
        vibe_core::machine_json_path(&vibe_core::layout::current_boot_dir().join(file))
    }

    #[test]
    fn decompiles_two_contributions_with_bodies() {
        let one = slot_boot("org.vibevm.world.addressable-specs", "0.1.0", "15.md");
        let two = slot_boot("org.vibevm.world.redbook", "0.2.0", "03.md");
        let text = format!(
            "\
<!-- header -->

<!-- vibe:static org.vibevm.world/addressable-specs \u{2014} {one} -->

# Addressable Specs

body line
<!-- vibe:static org.vibevm.world/redbook \u{2014} {two} -->

# Redbook
"
        );
        let c = decompile_static(&text).unwrap();
        assert_eq!(c.len(), 2);
        assert_eq!(c[0].origin, "org.vibevm.world/addressable-specs");
        assert_eq!(c[0].source_path, one);
        assert_eq!(c[0].order, 0);
        assert_eq!(c[1].origin, "org.vibevm.world/redbook");
        assert_eq!(c[1].order, 1);
        // The first region's body has non-zero lines (the second marker
        // bounds it).
        assert!(c[0].lines > 0);
        assert!(c[0].embeds.is_empty());
    }

    #[test]
    #[spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-089#TREE-SEGMENT-HASHES")]
    fn static_digest_raw_bytes() {
        let text = concat!(
            "<!-- vibe:static host — rules.md -->\r\n",
            "A\r\n",
            "<!-- vibe:static host — tail.md -->\r\n",
        );
        let rows = decompile_static(text).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(&text[rows[0].body_start..rows[0].body_end], "A\r\n");
        assert_eq!(rows[0].bytes, 3);
        assert_eq!(
            rows[0].content_sha256,
            "26ffd5886253906a36a7ea0f6e26056fc36472626cb4894bcb100a34dc69d1db"
        );
        assert_eq!(
            (rows[1].body_start, rows[1].body_end),
            (text.len(), text.len())
        );
        assert_eq!(rows[1].bytes, 0);
        assert_eq!(
            rows[1].content_sha256,
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        for row in &rows {
            assert_eq!(row.hash12, row.content_sha256[..12]);
            let json = serde_json::to_value(row).unwrap();
            for key in ["content_sha256", "hash12", "body_start", "body_end"] {
                assert!(json.get(key).is_none(), "v1 must omit {key}");
            }
        }
        let lf = decompile_static(&text.replace("\r\n", "\n")).unwrap();
        assert_ne!(lf[0].content_sha256, rows[0].content_sha256);
    }

    #[test]
    fn a_host_rel_path_origin_is_kept_verbatim() {
        let core = host_boot("00-core.md");
        let text = format!("<!-- vibe:static {core} \u{2014} {core} -->\nbody\n");
        let c = decompile_static(&text).unwrap();
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].origin, core);
    }

    #[test]
    fn a_non_marker_line_is_not_a_contribution() {
        // A plain heading or an em-dash-free comment is not a marker.
        let text = "# Heading\n<!-- vibe:static no-separator-here -->\ntext\n";
        assert!(decompile_static(text).unwrap().is_empty());
    }

    /// R4 architecture §7.1 — the active-transforms header is SKIPPABLE
    /// non-provenance to this decompiler: a header-bearing tape decompiles
    /// to exactly the contribution set of its header-free twin.
    ///
    /// Classification here is per-kind (only `vibe:static ` payloads become
    /// markers), so the header needs no code — but the codec-encoded token
    /// (`%2D` for the `--` a package name may carry) means the line is also
    /// not mistaken for anything else, and this pin is what keeps a future
    /// marker-widening honest about that.
    #[test]
    fn a_transforms_header_is_skippable_and_never_a_contribution() {
        let spec = slot_file("org.vibevm.world.x", "0.1.0", "b.md");
        let contribution =
            format!("<!-- vibe:static org.vibevm.world/x \u{2014} {spec} -->\n\nbody\n");
        let plain = format!("<!-- header -->\n\n{contribution}");
        let headered = format!(
            "<!-- header -->\n<!-- vibe:transforms org.demo/tools#first org.demo/a-%2Db#second -->\n\n{contribution}"
        );
        let observed = |text: &str| -> Vec<(String, String, u64, usize)> {
            decompile_static(text)
                .unwrap()
                .into_iter()
                .map(|c| (c.origin, c.source_path, c.order, c.embeds.len()))
                .collect()
        };
        assert_eq!(
            observed(&headered),
            observed(&plain),
            "the header adds no contribution and drops none"
        );
    }

    #[test]
    fn attributes_a_nested_embed_span() {
        let spec = slot_file("org.vibevm.world.x", "0.1.0", "b.md");
        let text = format!(
            "\
<!-- vibe:static org.vibevm.world/x \u{2014} {spec} -->

<!-- embed: spec://org.vibevm.core/vibevm/a/b#c -->
inner
<!-- /embed: spec://org.vibevm.core/vibevm/a/b#c -->
"
        );
        let c = decompile_static(&text).unwrap();
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].embeds.len(), 1);
        assert_eq!(
            c[0].embeds[0].address,
            "spec://org.vibevm.core/vibevm/a/b#c"
        );
        assert!(c[0].embeds[0].start_line < c[0].embeds[0].end_line);
    }

    #[test]
    fn reads_index_entries_in_order() {
        let static_lane =
            vibe_core::machine_json_path(&vibe_core::layout::current_boot_static_md());
        let core = host_boot("00-core.md");
        let dyn_entry = slot_boot("org.vibevm.ai-native.rust-ai-native-lang", "0.7.0", "20.md");
        let text = format!(
            "\
schema = 1
static = \"{static_lane}\"

[[entry]]
path = \"{core}\"
kind = \"static\"

[[entry]]
path = \"{dyn_entry}\"
kind = \"dynamic\"
when = \"os:linux\"
"
        );
        let parsed = read_index(&text).unwrap();
        assert_eq!(parsed.static_pointer.as_deref(), Some(static_lane.as_str()));
        assert_eq!(parsed.entries.len(), 2);
        assert_eq!(parsed.entries[0].order, 0);
        assert_eq!(parsed.entries[0].kind, IndexKind::Static);
        assert_eq!(parsed.entries[1].kind, IndexKind::Dynamic);
        assert_eq!(parsed.entries[1].when.as_deref(), Some("os:linux"));
    }

    #[test]
    fn maps_a_slot_path_to_its_package() {
        assert_eq!(
            slot_package(&slot_boot(
                "org.vibevm.ai-native.rust-ai-native-lang",
                "0.7.0",
                "20.md"
            )),
            Some((
                "org.vibevm.ai-native".to_string(),
                "rust-ai-native-lang".to_string()
            ))
        );
        assert_eq!(
            slot_package(&slot_boot("org.vibevm.world.redbook", "0.2.0", "03.md")),
            Some(("org.vibevm.world".to_string(), "redbook".to_string()))
        );
        // A host-authored path maps to no package.
        assert_eq!(slot_package(&host_boot("00-core.md")), None);
    }

    #[test]
    fn c1_provenance_decodes_exact_origin_and_path() {
        let origin = "org.demo/a--b-%雪";
        let path = "dir/a--b-/x%2D&雪.xml";
        let logical = format!("vibe:static {origin}{MARKER_SEP}{path}");
        let text = format!("{}\n\n<spec/>\n", c1(&logical));
        let contributions = decompile_static(&text).unwrap();
        assert_eq!(contributions.len(), 1);
        assert_eq!(contributions[0].origin, origin);
        assert_eq!(contributions[0].source_path, path);
    }

    #[test]
    fn malformed_unknown_and_noncanonical_c1_fail_instead_of_disappearing() {
        for text in [
            "<!-- vibe:c2 vibe:static origin — path -->\n",
            "<!-- vibe:c1 vibe:static origin — path% -->\n",
            "<!-- vibe:c1 vibe:static %41 — path -->\n",
        ] {
            let error = decompile_static(text).expect_err(text);
            assert!(
                matches!(error, StaticDecompileError::Codec { .. }),
                "{error}"
            );
        }
    }

    #[test]
    fn canonical_c1_provenance_requires_separator_and_nonempty_fields() {
        for (payload, reason) in [
            ("vibe:static origin", "separator"),
            ("vibe:static origin - path", "separator"),
            ("vibe:static  — path", "origin is empty"),
            ("vibe:static origin —  ", "path is empty"),
        ] {
            let text = c1(payload);
            let error = decompile_static(&text).expect_err(payload);
            assert!(
                matches!(
                    error,
                    StaticDecompileError::MalformedGeneratedProvenance { .. }
                ),
                "{payload:?}: {error}"
            );
            assert!(error.to_string().contains(reason), "{payload:?}: {error}");
        }
    }

    #[test]
    fn canonical_non_provenance_c1_genres_remain_skippable() {
        for payload in [
            "generated header",
            "RESOLUTION RULES — body",
            "RENAMED ANCHORS (short → heirs)",
            "vibe:hoisted org.demo/pkg — root",
            "vibe:transforms xml-minify",
        ] {
            assert!(
                decompile_static(&c1(payload)).unwrap().is_empty(),
                "{payload}"
            );
        }
    }

    #[test]
    fn every_unterminated_comment_is_a_typed_error_regardless_of_c1_spacing() {
        for text in [
            "<!-- vibe:c1 unterminated",
            "<!--vibe:c1 unterminated",
            "<!--  vibe:c1 unterminated",
            "<!--\nvibe:c1 unterminated",
            "<!-- authored but unterminated",
        ] {
            let error = decompile_static(text).expect_err(text);
            assert!(
                matches!(
                    error,
                    StaticDecompileError::UnterminatedXmlComment { line: 1 }
                ),
                "{text:?}: {error}"
            );
        }
    }

    #[test]
    fn multiline_c1_provenance_keeps_fields_and_body_line_accounting() {
        let origin = "org.demo/\nalpha";
        let path = "dir/\nentry.xml";
        let payload = format!("vibe:static {origin}{MARKER_SEP}{path}");
        let text = format!("{}\nBODY-A\nBODY-B\n", c1(&payload));

        let contributions = decompile_static(&text).unwrap();
        assert_eq!(contributions.len(), 1);
        assert_eq!(contributions[0].origin, origin);
        assert_eq!(contributions[0].source_path, path);
        assert_eq!(contributions[0].lines, 2);
        assert_eq!(contributions[0].bytes, "BODY-A\nBODY-B\n".len() as u64);
    }
}
