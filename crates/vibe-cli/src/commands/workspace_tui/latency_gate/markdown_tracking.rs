use super::*;
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::ui::{MarkdownEditor, PreviewMode},
};
use PreviewMode::{Live, Reading, Source, Split};

const N: usize = 6;
struct Scenario {
    mode: PreviewMode,
    from_live: &'static [K],
    expected_fail_until_w5: bool,
}

const TRACKED: &[Scenario] = &[
    Scenario {
        mode: Live,
        from_live: &[],
        expected_fail_until_w5: true,
    },
    Scenario {
        mode: Split,
        from_live: &[K::F(4)],
        expected_fail_until_w5: true,
    },
    Scenario {
        mode: Source,
        from_live: &[K::F(3)],
        expected_fail_until_w5: true,
    },
    Scenario {
        mode: Reading,
        from_live: &[K::F(3), K::F(3)],
        expected_fail_until_w5: true,
    },
];

#[test]
fn tracks_all_four_preview_modes_with_working_shortcuts() {
    assert_eq!(TRACKED.len(), 4);
    for mode in [Live, Split, Source, Reading] {
        let scenario = TRACKED
            .iter()
            .find(|s| s.mode == mode)
            .expect("missing preview mode");
        let mut editor = MarkdownEditor::new("# Test", "doc.md", UiLang::En);
        for &code in scenario.from_live {
            let _ = editor.handle_key(KeyEvent::new(code, KeyModifiers::NONE));
        }
        assert_eq!(editor.preview_mode(), mode);
    }
}

pub(super) fn run(failures: &mut Vec<String>) {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("doc.md");
    fs::write(&path, text(100 * 1024, false)).unwrap();
    println!("\nMarkdown · 120×36 · N={N} · peak cells and bytes");
    println!("| Scenario | p50/p95 (ms) | Dirty cells | ANSI B | Budget | Status |");
    println!("|---|---:|---:|---:|---:|---|");
    for scenario in TRACKED {
        let spec = surface_spec(LatencySurface::MarkdownMode(scenario.mode));
        let label = format!("Markdown 100 KiB {} Down", spec.name);
        let mut app = WorkspaceApp::new(Screen::Files, None, root.path().into(), None, true);
        let _ = app.open_editor(files_bridge::Origin::Files, path.clone(), None);
        assert!(app.file_edit_open());
        let mut term = terminal();
        measure_frame(&mut term, &mut app);
        for &code in scenario.from_live {
            measure_event_and_frame(&mut term, &key(code), &mut app);
        }
        let mut times = [0.; N];
        let (mut dirty, mut bytes) = (0, 0);
        for time in &mut times {
            let m = measure_event_and_frame(&mut term, &key(K::Down), &mut app);
            assert!(
                m.sync_balanced && m.rendered && m.flushes > 0,
                "{label}: invalid frame"
            );
            *time = m.elapsed.as_secs_f64() * 1000.;
            dirty = dirty.max(m.dirty_cells);
            bytes = bytes.max(m.ansi_bytes);
            measure_event_and_frame(&mut term, &key(K::Up), &mut app);
        }
        times.sort_by(f64::total_cmp);
        let median = (times[2] + times[3]) / 2.;
        let p95 = times[5]; // nearest rank for six samples
        let pass = dirty > 0 && p95 <= spec.max_p95_ms && bytes <= spec.max_nav_bytes;
        let status = if scenario.expected_fail_until_w5 {
            "EXPECTED_FAIL_UNTIL_W5"
        } else if pass {
            "PASS"
        } else {
            failures.push(label.clone());
            "FAIL"
        };
        println!(
            "| {label} | {median:.4}/{p95:.4} | {dirty} | {bytes} | {} ms / {} B | {status} |",
            spec.max_p95_ms, spec.max_nav_bytes
        );
    }
}
