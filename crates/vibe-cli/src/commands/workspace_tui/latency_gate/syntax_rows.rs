#![deny(unsafe_code)]

use super::{
    super::{EditorPrefs, UiLang, source_editor::SourceEditor},
    measuring_backend::{
        CountingWriter, FrameMetrics, MeasuredTerminal, MeasuringBackend, measure_draw,
    },
};
use crate::commands::tree::tui::{
    settings::ui_prefs::MinimapStylePref,
    theme::{PaletteName, Theme, Tier},
};
use ratatui_core::{
    layout::Rect,
    style::Color,
    terminal::{Terminal, TerminalOptions, Viewport},
};
use ratatui_crossterm::crossterm::event::{KeyCode as K, KeyEvent, KeyModifiers};
use std::time::{Duration, Instant};

const GRID: (u16, u16) = (120, 36);
const LARGE: usize = 2 * 1024 * 1024;
const DARK: PaletteName = PaletteName::MisanthropicDark;
const N: usize = 15;

pub(super) fn cascade_byte_limit(cols: u16, rows: u16) -> usize {
    4096 + 8 * usize::from(cols) * usize::from(rows)
}

pub(super) fn syntax_fixture(ext: &str, bytes: usize) -> String {
    let mut out = String::with_capacity(bytes);
    for i in 0.. {
        let line = match ext {
            "rs" => format!(
                "pub fn item_{i}(x: usize) -> bool {{ let s = \"val\"; let ok = true; x > {i} && ok && !s.is_empty() }}\n"
            ),
            "ts" => format!(
                "export function item_{i}(x: number): boolean {{ const s = \"val\"; return x > {i} && s.length > 0; }}\n"
            ),
            "sql" => format!(
                "SELECT id, name FROM users WHERE active = 1 AND role = 'admin' AND id > {i} ORDER BY id;\n"
            ),
            "cpp" => format!(
                "class Box_{i} {{ public: int count(int x) const {{ auto s = \"box\"; return x + {i}; }} }};\n"
            ),
            _ => panic!("unsupported extension: {ext}"),
        };
        if line.len() > bytes - out.len() {
            break;
        }
        out.push_str(&line);
    }
    if out.len() < bytes {
        out.push_str(&" ".repeat(bytes - out.len() - 1));
        out.push('\n');
    }
    out
}

pub(super) struct CascadeSmokeReport {
    pub(super) immediate_bytes: usize,
    pub(super) cumulative_repaint_bytes: usize,
    pub(super) changed_color_rows: usize,
}

#[derive(Default)]
pub(super) struct Sample {
    immediate: Duration,
    total: Duration,
    dirty: usize,
    bytes: usize,
    repaint: usize,
    pub(super) parses: u64,
    valid: bool,
}

pub(super) struct Session {
    pub(super) editor: SourceEditor,
    terminal: MeasuredTerminal,
    pub(super) theme: Theme,
    keywords: Vec<(u16, Color)>,
}

impl Session {
    pub(super) fn new(
        text: &str,
        ext: &str,
        (cols, rows): (u16, u16),
        minimap_style: MinimapStylePref,
    ) -> Self {
        let prefs = EditorPrefs {
            minimap_visible: true,
            minimap_style,
            ..Default::default()
        };
        let editor = SourceEditor::from_text(
            text,
            &format!("probe.{ext}"),
            UiLang::En,
            prefs,
            matches!(
                crate::commands::tree::tui::ui::editor::encoding::classify_open(
                    text.len(),
                    &text.as_bytes()[..text.len().min(8192)]
                ),
                crate::commands::tree::tui::ui::editor::OpenClass::PlainOnly
            ),
        );
        let terminal = Terminal::with_options(
            MeasuringBackend::new(CountingWriter::default()),
            TerminalOptions {
                viewport: Viewport::Fixed(Rect::new(0, 0, cols, rows)),
            },
        )
        .unwrap();
        Self {
            editor,
            terminal,
            theme: Theme::new(DARK, Tier::T3),
            keywords: Vec::new(),
        }
    }

    pub(super) fn draw(&mut self, capture: bool) -> FrameMetrics {
        let frame = measure_draw(&mut self.terminal, |area, buf| {
            self.editor.render(area, buf, &self.theme);
            if capture {
                self.keywords.clear();
                let body = self.editor.last_body_rect;
                for y in body.y..body.bottom() {
                    // Read the 'f' in each fixture's `fn`, never gutter or minimap cells.
                    for x in body.x..self.editor.last_minimap_rect.x.saturating_sub(2) {
                        if buf[(x, y)].symbol() == "f"
                            && buf[(x + 1, y)].symbol() == "n"
                            && buf[(x + 2, y)].symbol() == " "
                        {
                            self.keywords.push((y, buf[(x, y)].fg));
                            break;
                        }
                    }
                }
            }
        });
        assert!(frame.sync_balanced && frame.flushes > 0);
        frame
    }

    pub(super) fn key(&mut self, code: K) {
        self.editor
            .handle_key(KeyEvent::new(code, KeyModifiers::NONE));
    }

    pub(super) fn finish(&mut self, start: Instant, capture: bool) -> Sample {
        let frame = self.draw(capture);
        let mut sample = Sample {
            immediate: start.elapsed(),
            dirty: frame.dirty_cells,
            bytes: frame.ansi_bytes,
            valid: frame.dirty_cells > 0,
            ..Default::default()
        };
        while self.editor.has_pending_syntax() {
            assert!(
                start.elapsed() < Duration::from_secs(60),
                "syntax convergence timed out"
            );
            if self.editor.poll_syntax() {
                let repaint = self.draw(capture);
                sample.repaint += repaint.ansi_bytes;
                sample.dirty += repaint.dirty_cells;
            } else {
                std::thread::sleep(Duration::from_micros(100));
            }
        }
        sample.total = start.elapsed();
        sample.parses = self.editor.syntax_parse_count();
        sample
    }
}

fn cascade(text: &str, grid: (u16, u16), style: MinimapStylePref) -> (Sample, usize) {
    let mut session = Session::new(text, "rs", grid, style);
    session.key(K::End);
    let baseline = session.finish(Instant::now(), true);
    session.draw(true);
    let before = std::mem::take(&mut session.keywords);
    let start = Instant::now();
    session.key(K::Char('*'));
    let mut sample = session.finish(start, true);
    let changed = before
        .iter()
        .filter(|(y, fg)| {
            session
                .keywords
                .iter()
                .any(|(row, color)| row == y && color != fg)
        })
        .count();
    sample.valid &= changed >= 8 && baseline.parses > 0 && sample.parses > baseline.parses;
    (sample, changed)
}

pub(super) fn measure_cascade_smoke(cols: u16, rows: u16) -> CascadeSmokeReport {
    // Exercise Overview here; the release probe measures both Overview and Braille.
    let (sample, changed_color_rows) = cascade(
        &format!("/\n{}", syntax_fixture("rs", 4094)),
        (cols, rows),
        MinimapStylePref::Overview,
    );
    CascadeSmokeReport {
        immediate_bytes: sample.bytes,
        cumulative_repaint_bytes: sample.repaint,
        changed_color_rows,
    }
}

fn switch_theme(text: &str) -> Sample {
    let mut session = Session::new(text, "rs", GRID, MinimapStylePref::Braille);
    let baseline = session.finish(Instant::now(), true);
    session.draw(true);
    let before = session.keywords.first().copied().unwrap();
    let start = Instant::now();
    session.theme = Theme::new(PaletteName::MisanthropicLight, Tier::T3);
    let mut sample = session.finish(start, true);
    sample.parses -= baseline.parses;
    sample.valid &= baseline.parses > 0 && session.keywords[0].1 != before.1;
    sample
}

pub(super) fn measure_theme_switch_zero_reparse() -> (u64, bool) {
    let sample = switch_theme(&syntax_fixture("rs", 4096));
    (sample.parses, sample.valid)
}

fn open(text: &str, ext: &str) -> Sample {
    let start = Instant::now();
    let mut session = Session::new(text, ext, GRID, MinimapStylePref::Braille);
    let mut s = session.finish(start, false);
    s.valid &= if session.editor.plain_only {
        s.parses == 0
    } else {
        s.parses > 0 && session.editor.syntax.token_at(0, 1).is_some()
    };
    s
}

// A fresh test process per cold sample; startup and fixture construction are untimed.
const COLD: &str = "VIBE_SYNTAX_COLD_CHILD";
fn cold_open(ext: &str, bytes: usize) -> Sample {
    let result = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["w1c_syntax_release_probe", "--ignored", "--nocapture"])
        .env(COLD, format!("{ext}:{bytes}"))
        .output()
        .unwrap();
    assert!(result.status.success(), "{result:?}");
    let stdout = String::from_utf8(result.stdout).unwrap();
    let mut fields = stdout
        .split_once("cold-sample:")
        .unwrap()
        .1
        .split_whitespace()
        .map(|v| v.parse::<usize>().unwrap());
    Sample {
        immediate: Duration::from_nanos(fields.next().unwrap() as u64),
        total: Duration::from_nanos(fields.next().unwrap() as u64),
        dirty: fields.next().unwrap(),
        bytes: fields.next().unwrap(),
        repaint: fields.next().unwrap(),
        parses: fields.next().unwrap() as u64,
        valid: fields.next().unwrap() == 1,
    }
}

fn distribution(mut times: Vec<Duration>) -> String {
    times.sort_unstable();
    let ms = |p: usize| times[(times.len() * p).div_ceil(100) - 1].as_secs_f64() * 1000.;
    format!("{:.6}/{:.6}/{:.6}", ms(50usize), ms(95), ms(100))
}

#[derive(Default)]
struct Report(Vec<String>);
impl Report {
    fn row(
        &mut self,
        label: &str,
        samples: &[Sample],
        budget: &str,
        pass: impl Fn(&Sample) -> bool,
    ) {
        let peak = |metric: fn(&Sample) -> usize| samples.iter().map(metric).max().unwrap();
        let first = distribution(samples.iter().map(|s| s.immediate).collect());
        let total = distribution(samples.iter().map(|s| s.total).collect());
        // For N=5 or 15 the nearest-rank p95 is the maximum.
        let status = if samples.iter().all(|s| s.valid && pass(s)) {
            "PASS"
        } else {
            self.0.push(label.to_owned());
            "FAIL"
        };
        println!(
            "| SourceEditor {label} | {} | {first} | {total} | {} | {} | {} | {} | {budget} | {status} |",
            samples.len(),
            peak(|s| s.dirty),
            peak(|s| s.bytes),
            peak(|s| s.repaint),
            peak(|s| s.parses as usize)
        );
    }
}

pub(super) fn run_tier2_report() -> Vec<String> {
    if let Ok(bytes) = std::env::var(COLD) {
        let (ext, bytes) = bytes.split_once(":").unwrap_or(("rs", &bytes));
        let s = open(&syntax_fixture(ext, bytes.parse().unwrap()), ext);
        println!(
            "cold-sample: {} {} {} {} {} {} {}",
            s.immediate.as_nanos(),
            s.total.as_nanos(),
            s.dirty,
            s.bytes,
            s.repaint,
            s.parses,
            usize::from(s.valid)
        );
        return vec![];
    }
    let rust = syntax_fixture("rs", LARGE);
    let mut report = Report::default();
    println!(
        "\n| Scenario | N | Immediate p50/p95/max ms | Converged p50/p95/max ms | Peak total dirty | Immediate B max | Cumulative repaint B max | Parses max (delta for theme) | Budget | Status |"
    );
    println!("|---|---:|---:|---:|---:|---:|---:|---:|---|---|");
    let ms = Duration::from_millis;
    let mode = "T3 · 120×36 · Braille · Flat Vibrant";
    for (size, bytes, limit, ext, name) in [
        ("100 KiB", 100 * 1024, 250, "rs", "Rust"),
        ("2 MiB", LARGE, 600, "rs", "Rust"),
        ("100 KiB", 100 * 1024, 250, "sql", "SQL"),
        ("100 KiB", 100 * 1024, 250, "cpp", "C++"),
    ] {
        let cold: Vec<_> = (0..5).map(|_| cold_open(ext, bytes)).collect();
        report.row(
            &format!("{size} syntax ON · {name} · {mode} · open-to-color (cold)"),
            &cold,
            &format!("{limit} ms"),
            |s| s.total <= ms(limit),
        );
    }
    for (size, ext, name, text, limit) in [
        (
            "1 MiB",
            "rs",
            "Rust",
            &syntax_fixture("rs", 1024 * 1024),
            250,
        ),
        ("2 MiB", "rs", "Rust", &rust, 450),
        ("2 MiB", "ts", "TS", &syntax_fixture("ts", LARGE), 450),
        (
            "1 MiB",
            "sql",
            "SQL",
            &syntax_fixture("sql", 1024 * 1024),
            250,
        ),
        (
            "1 MiB",
            "cpp",
            "C++",
            &syntax_fixture("cpp", 1024 * 1024),
            400,
        ),
    ] {
        open(text, ext);
        let warm: Vec<_> = (0..5).map(|_| open(text, ext)).collect();
        report.row(
            &format!("{size} syntax ON · {name} · {mode} · open-to-color (warm)"),
            &warm,
            &format!("{limit} ms"),
            |s| s.total <= ms(limit),
        );
    }
    for (size, text) in [
        ("100 KiB", &syntax_fixture("rs", 100 * 1024)),
        ("2 MiB", &rust),
    ] {
        let prefix = format!("{size} syntax ON · Rust · {mode}");
        let mut session = Session::new(text, "rs", GRID, MinimapStylePref::Braille);
        session.key(K::End);
        session.key(K::Left);
        session.finish(Instant::now(), false);
        for (op, keys) in [
            ("cursor", [K::Left, K::Right]),
            ("typing", [K::Char(' '), K::Backspace]),
        ] {
            let samples: Vec<_> = (0..N)
                .map(|i| {
                    let before = session.editor.syntax_parse_count();
                    let start = Instant::now();
                    session.key(keys[i % 2]);
                    let mut s = session.finish(start, false);
                    s.valid &= before > 0 && (op == "cursor" || s.parses > before);
                    s
                })
                .collect();
            let budget = if op == "cursor" {
                "8 ms / 600 B"
            } else {
                "8 ms / 450 B target, 600 B hard"
            };
            report.row(&format!("{prefix} · {op}"), &samples, budget, |s| {
                s.immediate <= ms(8) && s.bytes <= if op == "cursor" { 600 } else { 450 }
            });
            if op == "typing" && size == "2 MiB" {
                report.row(
                    &format!("{prefix} · edit-to-color"),
                    &samples,
                    "50 ms",
                    |s| s.total <= ms(50),
                );
            }
        }
    }
    let text = format!("/\n{}", syntax_fixture("rs", LARGE - 2));
    for ((cols, rows), style, pref) in [
        (GRID, "Braille", MinimapStylePref::Braille),
        ((80, 24), "Overview", MinimapStylePref::Overview),
    ] {
        let samples: Vec<_> = (0..N)
            .map(|_| cascade(&text, (cols, rows), pref).0)
            .collect();
        let cap = cascade_byte_limit(cols, rows);
        report.row(&format!("2 MiB syntax-cascade-repaint · Rust · T3 · {cols}×{rows} · {style} · Flat Vibrant · block-open"), &samples, &format!("8 ms / 450 B target, 600 B hard; 100 ms / {cap} B"), |s| s.immediate <= ms(8) && s.bytes <= 450 && s.total <= ms(100) && s.repaint <= cap);
    }
    report.row(
        &format!("2 MiB syntax ON · Rust · {mode} · theme-switch"),
        &[switch_theme(&rust)],
        "0 parses",
        |s| s.parses == 0,
    );
    report.row(
        ">10 MiB Plain · large file · Rust",
        &[open(&syntax_fixture("rs", 11 * 1024 * 1024), "rs")],
        "0 parses",
        |s| s.parses == 0,
    );
    report.0
}
