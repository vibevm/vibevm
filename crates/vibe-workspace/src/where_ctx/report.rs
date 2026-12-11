//! Wire format and occurrence counting for `vibe where`.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-089#WHERE-HIT-REPORT");

use serde::Serialize;
use specmark::spec;

/// One row per occurrence, with fields declared in report sort order.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct WhereHit {
    pub spec_uri: Option<String>,
    pub package: Option<String>,
    pub version: Option<String>,
    pub layer: Option<String>,
    pub editable_source_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub authored_lines: Option<(u32, u32)>,
    pub lane_offset: Option<u64>,
    pub snippet: String,
}

/// The sorted, limited rows and the state of the complete result set.
#[derive(Debug, Serialize)]
pub struct WhereReport {
    pub protocol: &'static str,
    pub state: &'static str,
    pub hits: Vec<WhereHit>,
    pub total_matching: usize,
    pub truncated: bool,
}

/// Count every occurrence, then keep the first `limit` rows in report order.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-089#WHERE-HIT-REPORT")]
pub fn finish(mut hits: Vec<WhereHit>, limit: u16) -> anyhow::Result<WhereReport> {
    anyhow::ensure!(
        (1..=256).contains(&limit),
        "limit must be between 1 and 256"
    );
    let total_matching = hits.len();
    let state = match total_matching {
        0 => "not-found",
        1 => "unique",
        _ => "ambiguous",
    };
    let limit = usize::from(limit);
    hits.sort_unstable();
    hits.truncate(limit);
    Ok(WhereReport {
        protocol: "vibe-where-report/1",
        state,
        hits,
        total_matching,
        truncated: total_matching > limit,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn where_counts_before_limit() -> anyhow::Result<()> {
        let hit = |lane_offset| WhereHit {
            spec_uri: None,
            package: None,
            version: None,
            layer: None,
            editable_source_path: None,
            authored_lines: None,
            lane_offset,
            snippet: "A".into(),
        };
        let rows = vec![hit(Some(10)), hit(Some(2)), hit(None)];
        assert_eq!(
            serde_json::to_string(&rows[1])?,
            r#"{"spec_uri":null,"package":null,"version":null,"layer":null,"editable_source_path":null,"lane_offset":2,"snippet":"A"}"#
        );

        let report = finish(rows.clone(), 1)?;
        assert_eq!(report.protocol, "vibe-where-report/1");
        assert_eq!(report.state, "ambiguous");
        assert_eq!(report.total_matching, 3);
        assert!(report.truncated);
        assert_eq!(report.hits, [hit(None)]);

        let mut rows = rows;
        rows.push(hit(Some(2)));
        let all = finish(rows, 256)?;
        assert_eq!(all.total_matching, 4);
        assert!(!all.truncated);
        assert_eq!(
            all.hits,
            [hit(None), hit(Some(2)), hit(Some(2)), hit(Some(10))]
        );

        let single = finish(vec![hit(None)], 1)?;
        assert_eq!(single.state, "unique");
        assert_eq!(single.total_matching, 1);
        assert_eq!(single.hits, [hit(None)]);
        assert!(!single.truncated);

        let empty = finish(vec![], 1)?;
        assert_eq!(empty.state, "not-found");
        assert_eq!(empty.total_matching, 0);
        assert!(empty.hits.is_empty());
        assert!(!empty.truncated);
        for limit in [0, 257] {
            assert_eq!(
                finish(vec![], limit).unwrap_err().to_string(),
                "limit must be between 1 and 256"
            );
        }
        Ok(())
    }
}
