//! Dispatch a single query and limit the complete set of observations once.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-089#WHERE-POSITION-MODE");
use super::{
    layers::{Selection, Unit},
    sources::contained as origin,
    *,
};
use anyhow::{Result, ensure};
use std::path::Path;
use vibe_core::{machine_json_path, manifest::LayerName};
use vibe_safefs::Project;

/// Resolve a phrase or a one-based `file:line` in the selected workspace node.
/// ```
/// use vibe_workspace::where_ctx::{inspect, CodePositionProvider};
/// fn example(root: &std::path::Path, code: &dyn CodePositionProvider) -> anyhow::Result<()> {
///     let report = inspect(root, "src/lib.rs:1", 50, code)?;
///     assert!(report.hits.len() <= 50);
///     Ok(())
/// }
/// ```
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-089#WHERE-POSITION-MODE")]
pub fn inspect(
    root: &Path,
    query: &str,
    limit: u16,
    code: &dyn CodePositionProvider,
) -> Result<WhereReport> {
    WhereReport::inspect_anchored(root, None, query, limit, code)
}
impl WhereReport {
    /// Inspect an explicit Vibe/source pair without installing a persistent binding.
    pub fn inspect_anchored(
        root: &Path,
        bound_target: Option<&Path>,
        query: &str,
        limit: u16,
        code: &dyn CodePositionProvider,
    ) -> Result<Self> {
        ensure!(
            (1..=256).contains(&limit),
            "limit must be between 1 and 256"
        );
        let selected = match bound_target {
            Some(target) => Selection::discover_anchored(
                root,
                vibe_core::settings::settings_dir(),
                Some(target),
            )?,
            None => Selection::discover(root, vibe_core::settings::settings_dir())?,
        };
        finish(selected.hits(query, code)?, limit)
    }
}

impl Selection {
    pub(super) fn hits(
        &self,
        query: &str,
        code: &dyn CodePositionProvider,
    ) -> Result<Vec<WhereHit>> {
        if let Some((path, line)) = query.rsplit_once(':').filter(|(p, n)| {
            !p.is_empty() && !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit())
        }) {
            let Ok(n) = line.parse::<u64>() else {
                return Ok(Vec::new());
            };
            if n == 0 {
                return Ok(Vec::new());
            }
            if let Some(target) = self.bound_target.as_deref() {
                let source = target.join(path);
                if vibe_safefs::ensure_no_follow_walk(target, &source, false).is_ok()
                    && source.is_file()
                {
                    return code.hits(target, &source, n);
                }
            }
            let path = self.root.join(path);
            let mut hits = Vec::new();
            if vibe_safefs::ensure_no_follow_walk(&self.root, &path, false).is_ok()
                && path.is_file()
            {
                hits = code.hits(&self.root, &path, n)?;
                hits.extend(lane(
                    &self.root,
                    &path,
                    n,
                    None,
                    self.bound_target.as_deref(),
                )?);
            } else {
                for unit in self.effective() {
                    if path == unit.path
                        && let Some((at, line)) = line_at(&unit.raw, n)
                        && at < unit.span.end
                        && at + line.len() >= unit.span.start
                    {
                        hits.push(unit.hit(line));
                    } else if path.starts_with(&unit.root) {
                        hits.extend(
                            lane(&unit.root, &path, n, Some(unit), None).unwrap_or_default(),
                        );
                    }
                }
            }
            return Ok(hits);
        }
        let dialect_hits = if query.starts_with("spec://") || query.starts_with('#') {
            super::dialect::hits(&self.root, self.bound_target.as_deref(), query)?
        } else {
            Vec::new()
        };
        let mut hits = if dialect_hits.is_empty() {
            phrase::phrase_hits_anchored(
                &self.root,
                "project",
                query,
                self.bound_target.as_deref(),
            )?
        } else {
            dialect_hits
        };
        let folded: String = query.chars().flat_map(char::to_lowercase).collect();
        hits.retain(|h| {
            h.lane_offset.is_some()
                || !self
                    .units
                    .iter()
                    .any(|u| u.replaces(LayerName::Project, h.spec_uri.as_deref()))
        });
        for unit in self.effective() {
            for line in unit.row.source_text.lines() {
                hits.extend(
                    phrase::occurrences(line, &folded)
                        .into_iter()
                        .map(|_| unit.hit(line)),
                );
            }
        }
        Ok(hits)
    }
    fn effective(&self) -> impl Iterator<Item = &Unit> {
        self.units.iter().filter(|u| {
            !self
                .units
                .iter()
                .any(|r| r.replaces(u.row.layer, Some(&u.row.source)))
        })
    }
}
impl Unit {
    fn hit(&self, line: &str) -> WhereHit {
        WhereHit::code_edge(self.row.source.clone(), &self.owner, line)
    }
}
fn line_at(text: &str, n: u64) -> Option<(usize, &str)> {
    let mut lines = text.split_inclusive('\n');
    let offset = lines
        .by_ref()
        .take(usize::try_from(n.checked_sub(1)?).ok()?)
        .map(str::len)
        .sum();
    Some((offset, lines.next()?.lines().next()?))
}
fn lane(
    root: &Path,
    path: &Path,
    n: u64,
    unit: Option<&Unit>,
    bound_target: Option<&Path>,
) -> Result<Option<WhereHit>> {
    if crate::boot_artifacts::resolve_static_path(root)?.as_deref() != Some(path) {
        return Ok(None);
    }
    let Some(bytes) =
        Project::open(root)?.read_source_bytes(&machine_json_path(path.strip_prefix(root)?))?
    else {
        return Ok(None);
    };
    let text = std::str::from_utf8(&bytes)?;
    let Some((at, line)) = line_at(text, n) else {
        return Ok(None);
    };
    let Some(part) = crate::tree::artifacts::decompile_static(text)?
        .into_iter()
        .find(|p| (p.body_start..p.body_end).contains(&at))
    else {
        return Ok(None);
    };
    if part
        .embeds
        .iter()
        .any(|e| n == e.start_line || n == e.end_line)
    {
        return Ok(None);
    }
    let uri = part
        .embeds
        .iter()
        .filter(|e| e.start_line < n && n < e.end_line)
        .max_by_key(|e| e.start_line)
        .map(|e| e.address.as_str());
    let src = Path::new(&part.source_path);
    let mut hit = if let Some(unit) = unit {
        if let Some(uri) = uri {
            if uri != unit.row.source {
                return Ok(None);
            }
        } else {
            if root.join(src) != unit.path {
                return Ok(None);
            }
            let body = &text[part.body_start..part.body_end];
            let Some(start) = body.find(unit.raw.trim_end()) else {
                return Ok(None);
            };
            if !(unit.span.start + start..unit.span.end + start).contains(&(at - part.body_start)) {
                return Ok(None);
            }
        }
        unit.hit(line)
    } else if let Some(uri) = uri {
        let source = layers::resolve_file(root, "project", uri)
            .map(|p| origin(root, "project", None, &p, bound_target))
            .unwrap_or_default();
        let mut h = WhereHit::code_edge(uri.into(), &source, line);
        if h.layer.is_none() {
            h.layer = Some(
                if h.package
                    == origin(root, "project", None, Path::new("vibe.toml"), bound_target).package
                {
                    "project"
                } else {
                    "dependency"
                }
                .into(),
            )
        }
        h
    } else {
        let o = origin(
            root,
            "project",
            src.starts_with(vibe_core::layout::current_vibedeps_root())
                .then_some(part.origin.as_str()),
            src,
            bound_target,
        );
        WhereHit {
            spec_uri: None,
            package: o.package,
            version: o.version,
            layer: o.layer,
            editable_source_path: o.editable_source_path,
            authored_lines: None,
            lane_offset: None,
            snippet: line.into(),
        }
    };
    hit.lane_offset = Some(at as u64);
    Ok(Some(hit))
}
