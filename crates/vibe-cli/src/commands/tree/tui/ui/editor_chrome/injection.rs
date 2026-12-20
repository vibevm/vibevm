#![deny(unsafe_code)]
use std::ops::Range;

/// Half-open ranges in document coordinates, excluding host delimiters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct InjectionRegion {
    pub language: String,
    pub declared_lang: Option<String>,
    pub lines: Range<usize>,
    pub byte_range: Range<usize>,
    pub inner_indent: u16,
}

pub(crate) fn injection_at(
    regions: &[InjectionRegion],
    line: usize,
    byte_offset: Option<usize>,
) -> Option<&InjectionRegion> {
    regions
        .iter()
        .filter(|r| {
            r.lines.contains(&line) && byte_offset.is_none_or(|b| r.byte_range.contains(&b))
        })
        .min_by_key(|r| (r.lines.len(), r.byte_range.len()))
}

pub(crate) fn injections_in(
    regions: &[InjectionRegion],
    rows: Range<usize>,
) -> Vec<&InjectionRegion> {
    regions
        .iter()
        .filter(|r| {
            !rows.is_empty()
                && !r.lines.is_empty()
                && r.lines.start < rows.end
                && rows.start < r.lines.end
        })
        .collect()
}

#[test]
fn innermost_wins_independently_of_order() {
    let region = |lines, byte_range| InjectionRegion {
        lines,
        byte_range,
        language: "Plain".into(),
        declared_lang: None,
        inner_indent: 0,
    };
    let mut regions = [
        region(1..10, 0..100),
        region(2..4, 10..40),
        region(2..4, 12..20),
    ];
    for _ in 0..2 {
        assert_eq!(injection_at(&regions, 3, None).unwrap().byte_range, 12..20);
        assert_eq!(
            injection_at(&regions, 3, Some(20)).unwrap().byte_range,
            10..40
        );
        assert_eq!(injections_in(&regions, 4..5).len(), 1);
        assert!(injections_in(&regions, 3..3).is_empty());
        regions.reverse();
    }
}
