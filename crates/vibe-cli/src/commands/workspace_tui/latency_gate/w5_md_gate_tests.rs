use super::super::super::surface::{LatencySurface, surface_spec};
use super::{TRACKED_SIZES, measure_markdown_mode_down};
use crate::commands::tree::tui::ui::PreviewMode::{Live, Reading, Source, Split};

#[test]
fn markdown_latency_gate_unlocked_strict_with_variant_a_reading_budget_and_2m_size() {
    assert!(TRACKED_SIZES.contains(&(100 * 1024)));
    assert!(TRACKED_SIZES.contains(&(2 * 1024 * 1024)));

    for mode in [Live, Split, Source, Reading] {
        let spec = surface_spec(LatencySurface::MarkdownMode(mode));
        assert!(spec.strict_in_w1, "{mode:?} must be strict in W5");
        let expected_bytes = if mode == Reading { 8192 } else { 600 };
        assert_eq!(spec.max_nav_bytes, expected_bytes);
    }

    for mode in [Live, Split, Source, Reading] {
        let spec = surface_spec(LatencySurface::MarkdownMode(mode));
        let m = measure_markdown_mode_down(100 * 1024, mode);
        assert!(m.sync_balanced && m.rendered && m.flushes > 0 && m.dirty_cells > 0);
        assert!(
            m.ansi_bytes <= spec.max_nav_bytes,
            "Markdown 100 KiB {mode:?} emitted {} B > {} B",
            m.ansi_bytes,
            spec.max_nav_bytes
        );
    }
}
