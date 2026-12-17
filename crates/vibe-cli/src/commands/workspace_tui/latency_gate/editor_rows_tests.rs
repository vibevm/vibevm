use super::{EDITOR_SCENARIOS, measure_source_editor_sample};

#[test]
fn source_editor_matrix_covers_required_sizes_grids_ops_and_braille_states() {
    for size in [100 * 1024, 2 * 1024 * 1024, 100 * 1024 * 1024] {
        for grid in [(80, 24), (120, 36), (240, 70)] {
            for braille_on in [true, false] {
                assert!(
                    EDITOR_SCENARIOS.iter().any(|s| s.size_bytes == size
                        && s.grid == grid
                        && s.braille_on == braille_on),
                    "missing scenario size={size} grid={grid:?} braille={braille_on}"
                );
            }
        }
    }
}

#[test]
fn source_editor_tier1_cursor_and_typing_stay_within_600_bytes_braille_on_and_off() {
    for braille_on in [true, false] {
        let cursor = measure_source_editor_sample(100 * 1024, (120, 36), braille_on, false);
        assert!(cursor.sync_balanced && cursor.flushes > 0 && cursor.dirty_cells > 0);
        assert!(
            cursor.ansi_bytes <= 600,
            "braille={braille_on} cursor emitted {} B > 600 B",
            cursor.ansi_bytes
        );

        let typing = measure_source_editor_sample(100 * 1024, (120, 36), braille_on, true);
        assert!(typing.sync_balanced && typing.flushes > 0 && typing.dirty_cells > 0);
        assert!(
            typing.ansi_bytes <= 600,
            "braille={braille_on} typing emitted {} B > 600 B",
            typing.ansi_bytes
        );
    }
}
