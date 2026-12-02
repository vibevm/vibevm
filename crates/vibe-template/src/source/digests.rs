specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-075#TEMPLATE-DIGEST-SOURCE");
use super::*;
/// One file's digest and, when the source carries it, its byte size.
///
/// ```
/// use vibe_template::DigestEntry;
///
/// let entry = DigestEntry { sha256: "a".repeat(64), size: Some(58_299_872) };
/// assert_eq!(entry.sha256.len(), 64);
/// assert_eq!(entry.size, Some(58_299_872));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DigestEntry {
    pub sha256: String,
    pub size: Option<u64>,
}

/// The digests of one produced version, by file name.
///
/// ```
/// use std::collections::BTreeMap;
/// use vibe_template::{DigestEntry, DigestTable};
///
/// let mut entries = BTreeMap::new();
/// entries.insert(
///     "node-v24.22.2-linux-x64.tar.gz".to_string(),
///     DigestEntry { sha256: "a".repeat(64), size: None },
/// );
/// let table = DigestTable::from_entries(entries);
/// assert!(table.get("node-v24.22.2-linux-x64.tar.gz").is_some());
/// assert!(DigestTable::default().get("anything").is_none());
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DigestTable {
    entries: BTreeMap<String, DigestEntry>,
}

impl DigestTable {
    /// `sha256sum(1)` output: one `<digest><space>[*]<name>` pair per line,
    /// other lines skipped, a duplicate name an error.
    ///
    /// ```
    /// use vibe_template::DigestTable;
    ///
    /// let table = DigestTable::parse_sha256sums(&format!(
    ///     "not a pair\n{}  *node-v1.tar.gz\n", "b".repeat(64)
    /// ))?;
    /// assert_eq!(table.get("node-v1.tar.gz").map(|e| e.sha256.as_str()), Some("b".repeat(64).as_str()));
    /// assert!(table.get("absent").is_none());
    /// # Ok::<(), vibe_template::RenderError>(())
    /// ```
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-075#TEMPLATE-DIGEST-SOURCE")]
    pub fn parse_sha256sums(text: &str) -> Result<Self, RenderError> {
        let mut entries: BTreeMap<String, DigestEntry> = BTreeMap::new();
        for line in text.lines() {
            let mut fields = line.split_whitespace();
            let (Some(digest), Some(name), None) = (fields.next(), fields.next(), fields.next())
            else {
                continue;
            };
            if digest.len() != 64 || !digest.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                continue;
            }
            let name = name.strip_prefix('*').unwrap_or(name);
            if entries
                .insert(
                    name.to_string(),
                    DigestEntry {
                        sha256: digest.to_ascii_lowercase(),
                        size: None,
                    },
                )
                .is_some()
            {
                return Err(RenderError::template(format!(
                    "the digest document names `{name}` twice"
                )));
            }
        }
        Ok(Self { entries })
    }

    /// A JSON checksum manifest, read through the declared source.
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-075#TEMPLATE-DIGEST-SOURCE")]
    pub fn parse(section: &TemplateSection, text: &str) -> Result<Self, RenderError> {
        match &section.digests {
            // A template that declares no digest source has no digest
            // document to read and no digest variable to fill — the
            // empty table is the whole truth about its inputs
            // (PROP-075 `#TEMPLATE-NO-DIGEST`).
            None => Ok(Self::default()),
            Some(DigestSource::Sha256Sums { .. }) => Self::parse_sha256sums(text),
            Some(DigestSource::Json {
                select,
                file_field,
                digest_field,
                size_field,
                ..
            }) => Self::parse_json(
                text,
                select,
                file_field,
                digest_field,
                size_field.as_deref(),
            ),
        }
    }

    fn parse_json(
        text: &str,
        select: &str,
        file_field: &str,
        digest_field: &str,
        size_field: Option<&str>,
    ) -> Result<Self, RenderError> {
        let value: serde_json::Value = serde_json::from_str(text).map_err(|error| {
            RenderError::template(format!("the digest document is not JSON: {error}"))
        })?;
        let pointed = if select.is_empty() {
            Some(&value)
        } else {
            value.pointer(select)
        };
        let rows: Box<dyn Iterator<Item = (Option<&str>, &serde_json::Value)> + '_> = if file_field
            == "$key"
            && let Some(map) = pointed.and_then(|v| v.as_object())
        {
            Box::new(map.iter().map(|(k, v)| (Some(k.as_str()), v)))
        } else {
            let array=pointed.and_then(|v|v.as_array()).ok_or_else(||RenderError::template(format!("[template.digests].select `{select}` does not point at an array of objects or a keyed digest table")))?;
            Box::new(array.iter().map(|v| (None, v)))
        };
        let mut entries = BTreeMap::new();
        for (key, element) in rows {
            let Some(object) = element.as_object() else {
                continue;
            };
            let (Some(name), Some(digest)) = (
                key.or_else(|| object.get(file_field).and_then(|v| v.as_str())),
                object.get(digest_field).and_then(|v| v.as_str()),
            ) else {
                continue;
            };
            let size = size_field
                .and_then(|field| object.get(field))
                .and_then(size_of);
            if entries
                .insert(
                    name.to_string(),
                    DigestEntry {
                        sha256: digest.to_ascii_lowercase(),
                        size,
                    },
                )
                .is_some()
            {
                return Err(RenderError::template(format!(
                    "the digest document names `{name}` twice"
                )));
            }
        }
        Ok(Self { entries })
    }

    /// The entry for one file name, if the document names it.
    pub fn get(&self, file: &str) -> Option<&DigestEntry> {
        self.entries.get(file)
    }

    /// Build a table directly, for a caller that already has the pairs.
    pub fn from_entries(entries: BTreeMap<String, DigestEntry>) -> Self {
        Self { entries }
    }
}

fn size_of(value: &serde_json::Value) -> Option<u64> {
    value
        .as_u64()
        .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
}
