#![deny(unsafe_code)]

use super::measuring_backend::{
    CountingWriter, FrameMetrics, MeasuredTerminal, MeasuringBackend, measure_draw,
};
use crate::commands::tree::tui::{
    theme::{PaletteName, Theme, Tier},
    ui::editor::{
        EditorCommand, EditorPosition, MinimapCapabilities, MinimapConfig, MinimapProvider,
        MinimapStyle, MinimapWidth, TextDocument, TextEditorWidget, effective_minimap_style,
    },
};
use ratatui_core::{
    layout::Rect,
    terminal::{Terminal, TerminalOptions, Viewport},
};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct EditorScenario {
    pub(super) size_bytes: usize,
    pub(super) grid: (u16, u16),
    pub(super) braille_on: bool,
}

const SIZES: [(usize, &str); 3] = [
    (100 * 1024, "100 KiB"),
    (2 * 1024 * 1024, "2 MiB"),
    (100 * 1024 * 1024, "100 MiB"),
];
const GRIDS: [(u16, u16); 3] = [(80, 24), (120, 36), (240, 70)];
const PER_SIZE: usize = GRIDS.len() * 2;
const N: usize = 15;

pub(super) const EDITOR_SCENARIOS: &[EditorScenario] = &{
    let mut rows = [EditorScenario {
        size_bytes: 0,
        grid: (0, 0),
        braille_on: false,
    }; SIZES.len() * PER_SIZE];
    let mut i = 0;
    while i < rows.len() {
        rows[i] = EditorScenario {
            size_bytes: SIZES[i / PER_SIZE].0,
            grid: GRIDS[(i % PER_SIZE) / 2],
            braille_on: i % 2 == 0,
        };
        i += 1;
    }
    rows
};

fn document(size_bytes: usize) -> TextDocument {
    let line = format!(
        "{:<63}\n",
        "    let value = source.read_line().unwrap_or_default();"
    );
    let mut text = line.repeat(size_bytes.div_ceil(line.len()));
    text.truncate(size_bytes);
    TextDocument::from_str(&text, None)
}

fn minimap_config(grid: (u16, u16), braille_on: bool, theme: &Theme) -> MinimapConfig {
    MinimapConfig {
        style: MinimapStyle::Braille,
        width: MinimapWidth::Normal,
        visible: braille_on,
        capabilities: MinimapCapabilities {
            area_width: grid.0,
            supports_braille: true,
            tier: theme.tier(),
        },
    }
}

fn set_minimap(widget: &mut TextEditorWidget, grid: (u16, u16), braille_on: bool, theme: &Theme) {
    let config = minimap_config(grid, braille_on, theme);
    let provider = MinimapProvider::new(widget.document().rope().clone(), config);
    widget.set_right_margin(Box::new(provider));
}

fn build_widget(
    doc: TextDocument,
    grid: (u16, u16),
    braille_on: bool,
    theme: &Theme,
) -> TextEditorWidget {
    let mut widget = TextEditorWidget::new(doc);
    widget.set_chrome(true, true, true);
    set_minimap(&mut widget, grid, braille_on, theme);
    widget
}

fn baseline(widget: &mut TextEditorWidget, grid: (u16, u16), theme: &Theme) -> MeasuredTerminal {
    let line = widget.document().len_lines() / 2;
    widget.restore_position(EditorPosition {
        line,
        col: 4,
        scroll_top: line.saturating_sub(usize::from(grid.1 / 2)),
        view_mode: 0,
    });
    let mut terminal = Terminal::with_options(
        MeasuringBackend::new(CountingWriter::default()),
        TerminalOptions {
            viewport: Viewport::Fixed(Rect::new(0, 0, grid.0, grid.1)),
        },
    )
    .unwrap();
    terminal
        .draw(|f| widget.draw(f.area(), theme, f.buffer_mut()))
        .unwrap();
    terminal
}

fn sample(
    terminal: &mut MeasuredTerminal,
    widget: &mut TextEditorWidget,
    theme: &Theme,
    scenario: EditorScenario,
    command: EditorCommand,
) -> FrameMetrics {
    let start = Instant::now();
    widget.execute(command);
    if scenario.braille_on
        && matches!(
            command,
            EditorCommand::InsertChar(_) | EditorCommand::Backspace
        )
    {
        set_minimap(widget, scenario.grid, true, theme);
    }
    let mut frame = measure_draw(terminal, |area, buf| widget.draw(area, theme, buf));
    frame.elapsed = start.elapsed();
    frame
}

pub(super) fn measure_source_editor_sample(
    size_bytes: usize,
    grid: (u16, u16),
    braille_on: bool,
    typing: bool,
) -> FrameMetrics {
    let theme = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let scenario = EditorScenario {
        size_bytes,
        grid,
        braille_on,
    };
    let mut widget = build_widget(document(size_bytes), grid, braille_on, &theme);
    let mut terminal = baseline(&mut widget, grid, &theme);
    let command = if typing {
        EditorCommand::InsertChar('x')
    } else {
        EditorCommand::MoveDown
    };
    sample(&mut terminal, &mut widget, &theme, scenario, command)
}

fn report(label: String, frames: &[FrameMetrics; N], failures: &mut Vec<String>) {
    let mut times = frames.each_ref().map(|frame| frame.elapsed);
    times.sort_unstable();
    let p50 = times[N / 2];
    let p95 = times[(95 * N).div_ceil(100) - 1];
    let dirty = frames.iter().map(|f| f.dirty_cells).max().unwrap();
    let bytes = frames.iter().map(|f| f.ansi_bytes).max().unwrap();
    let pass = frames
        .iter()
        .all(|f| f.sync_balanced && f.flushes > 0 && f.dirty_cells > 0)
        && p95 <= Duration::from_millis(8)
        && bytes <= 600;
    println!(
        "| {label} | {:.3}/{:.3} | {dirty} | {bytes} | 8 ms / 600 B | {} |",
        p50.as_secs_f64() * 1000.,
        p95.as_secs_f64() * 1000.,
        if pass { "PASS" } else { "FAIL" }
    );
    if !pass {
        failures.push(label);
    }
}

pub(super) fn run_tier2(failures: &mut Vec<String>) {
    use EditorCommand::{Backspace, InsertChar, MoveDown, MoveUp};
    println!("\nSourceEditor · strict <= 8 ms / <= 600 B · N={N}\n");
    println!("| Scenario | p50/p95 (ms) | Dirty cells | ANSI B | Budget | Status |");
    println!("|---|---:|---:|---:|---|---|");
    let theme = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    for ((size, name), rows) in SIZES
        .into_iter()
        .zip(EDITOR_SCENARIOS.chunks_exact(PER_SIZE))
    {
        let mut widget = build_widget(document(size), rows[0].grid, rows[0].braille_on, &theme);
        for (index, &scenario) in rows.iter().enumerate() {
            let EditorScenario {
                grid, braille_on, ..
            } = scenario;
            if index != 0 {
                set_minimap(&mut widget, grid, braille_on, &theme);
            }
            let config = minimap_config(grid, braille_on, &theme);
            let stress = size == 100 * 1024 * 1024;
            let mode = if !config.visible {
                if stress {
                    "PlainOnly (OFF)"
                } else {
                    "Braille OFF"
                }
            } else {
                match effective_minimap_style(config.style, config.capabilities) {
                    MinimapStyle::Overview => "Overview (fallback)",
                    MinimapStyle::Braille if stress => "Braille (stress ON)",
                    MinimapStyle::Braille => "Braille ON",
                    MinimapStyle::HalfBlock => "HalfBlock (fallback)",
                    MinimapStyle::Off => "OFF",
                }
            };
            for (op, commands) in [
                ("Cursor", [MoveDown, MoveUp]),
                ("Typing", [InsertChar('x'), Backspace]),
            ] {
                let mut terminal = baseline(&mut widget, grid, &theme);
                let frames = std::array::from_fn(|i| {
                    sample(
                        &mut terminal,
                        &mut widget,
                        &theme,
                        scenario,
                        commands[i % 2],
                    )
                });
                // Complete the last pair outside the budget to restore the shared fixture.
                if N % 2 != 0 {
                    widget.execute(commands[1]);
                }
                report(
                    format!("{name} {}x{} {mode} {op}", grid.0, grid.1),
                    &frames,
                    failures,
                );
            }
        }
    }
}

#[cfg(test)]
#[path = "editor_rows_tests.rs"]
mod editor_rows_tests;
