#![deny(unsafe_code)]
use super::*;
use crate::commands::workspace_tui::agents_stage::{hint_mode::Hints, layout::Preset};
use std::sync::{Arc, Mutex};
use vibe_agents::term::Terminal;
#[cfg(unix)]
#[path = "w3_frames/live.rs"]
mod live;
#[test]
fn w3_replay() -> Result<()> {
    let Some(dir) = std::env::var_os("VIBE_W3_CAPTURES").map(PathBuf::from) else {
        return Ok(());
    };
    std::fs::create_dir_all(&dir)?;
    for (locale, lang) in [("ru", UiLang::Ru), ("en", UiLang::En)] {
        for tier in [Tier::T0, Tier::T3] {
            let mut a = roster(std::path::Path::new("project"), 4);
            a.lang = lang;
            a.theme = Theme::new(PaletteName::RosePine, tier);
            let save = |name: &str, a: &mut WorkspaceApp| {
                std::fs::write(
                    dir.join(format!("{name}-{locale}-{tier:?}.ansi")),
                    ansi(&frame(a, 120, 36)),
                )
            };
            frame(&mut a, 120, 36);
            let st = &mut a.roster.pult.stage;
            let ids = st.order.clone();
            for (i, id) in ids.iter().enumerate() {
                let s = st.sessions.get_mut(id).unwrap();
                s.title = ["auth-retry", "search", "docs", "checks"][i].into();
                s.hosted = true;
                s.cwd = "project".into();
                s.root = s.cwd.clone();
                let mut t = Terminal::new(44, 24, 100);
                t.feed(b"src/main.rs:88:5\r\nhttps://example.org/guide\r\nsearch: 21 passed\r\nsrc/lib.rs:10:2\r\n");
                s.terminal = Some(Arc::new(Mutex::new(t)));
            }
            st.place(ids[0].clone(), 1, false);
            st.layout.rail = false;
            for (state, name) in [
                (State::Idle, "idle"),
                (State::Asking, "asking"),
                (State::Working, "working"),
                (State::Unknown, "unknown"),
            ] {
                a.roster.snapshot.rows[0].attention_state = state;
                let st = &mut a.roster.pult.stage;
                st.compose(Some(("src/main.rs:88".into(), "run_checks();".into())));
                let m = st.message.as_mut().unwrap();
                m.confirm = state == State::Unknown;
                m.draft = lang
                    .tr("Check the retry path", "Проверь повторную попытку")
                    .into();
                if state == State::Working {
                    st.sessions.get_mut(&ids[0]).unwrap().queue =
                        vec!["src/main.rs".into(), "src/lib.rs".into()];
                }
                save(name, &mut a)?;
            }
            let st = &mut a.roster.pult.stage;
            st.message = None;
            st.sessions.get_mut(&ids[0]).unwrap().queue.clear();
            st.sessions.get_mut(&ids[0]).unwrap().delivery_notice = lang
                .tr("inserted, not sent", "вставлено, не отправлено")
                .into();
            save("withheld", &mut a)?;
            let st = &mut a.roster.pult.stage;
            st.sessions
                .get_mut(&ids[0])
                .unwrap()
                .delivery_notice
                .clear();
            st.compose(None);
            st.message.as_mut().unwrap().draft = "x".repeat(40960);
            save("large", &mut a)?;
            let st = &mut a.roster.pult.stage;
            st.message = None;
            let mut gate = vibe_agents::runtime::osc52::Osc52Gate::new("a", "main", "shell", false);
            let mut settings = Default::default();
            gate.tick(
                0,
                Some(&mut settings),
                [vibe_agents::term::Osc52Write {
                    selections: "c".into(),
                    text: "x".repeat(1229),
                }],
            );
            for (cols, name) in [(90, "consent"), (46, "pair-consent")] {
                let st = &mut a.roster.pult.stage;
                if cols == 46 {
                    st.layout.preset(Preset::Pair(Some(
                        crate::commands::workspace_tui::agents_stage::layout::Axis::Across,
                    )));
                    st.place(ids[1].clone(), 2, false);
                    st.layout.focus(1);
                }
                let (short, full) = gate.strip(100, "auth-retry", cols, locale == "ru").unwrap();
                st.sessions.get_mut(&ids[0]).unwrap().consent = Some((1, short, full));
                save(name, &mut a)?;
            }
            let st = &mut a.roster.pult.stage;
            st.sessions.get_mut(&ids[0]).unwrap().consent = None;
            let hits = st.hits(true);
            assert!(!hits.is_empty());
            st.hints = Some(Hints {
                hits,
                ..Default::default()
            });
            save("hints", &mut a)?;
            let st = &mut a.roster.pult.stage;
            st.hints = None;
            st.link = st.hits(false).into_iter().next();
            st.link_popup = true;
            save("file-menu", &mut a)?;
            let st = &mut a.roster.pult.stage;
            st.link = st
                .hits(false)
                .into_iter()
                .find(|h| h.raw.starts_with("https://"));
            st.preview = Some(Arc::new(Mutex::new(Some(
                "Guide · example.org · Search".into(),
            ))));
            save("web-menu", &mut a)?;
            a.roster.pult.stage.preview = None;
            let st = &mut a.roster.pult.stage;
            st.link.as_mut().unwrap().raw = r"\\invalid.example\share\main.rs".into();
            st.unc = true;
            save("network-confirm", &mut a)?;
            let st = &mut a.roster.pult.stage;
            st.unc = false;
            st.link_popup = false;
            st.link = None;
            for id in &ids[..2] {
                let term = st.sessions[id].terminal.clone().unwrap();
                let mut t = term.lock().unwrap();
                t.feed(b"\x1b[2J\x1b[H");
                for i in 0..18 {
                    t.feed(format!("https://a.org/search/{i} https://b.org/{i}\r\n").as_bytes());
                }
            }
            let hits = st.hits(true);
            assert!(hits.len() > 29);
            st.hints = Some(Hints {
                hits,
                ..Default::default()
            });
            save("hints-overflow", &mut a)?;
            let st = &mut a.roster.pult.stage;
            st.hints = None;
            st.layout.rail = false;
            send_key(&mut a, KeyCode::F(7), M::NONE);
            for c in "search".chars() {
                send_key(&mut a, KeyCode::Char(c), M::NONE);
            }
            save("find", &mut a)?;
            let st = &mut a.roster.pult.stage;
            st.page = Some(crate::commands::workspace_tui::agents_stage::settings::Page::default());
            st.page.as_mut().unwrap().tab = 5;
            save("delivery-settings", &mut a)?;
            let st = &mut a.roster.pult.stage;
            st.page = None;
            st.sessions.get_mut(&ids[0]).unwrap().display.find = None;
            for id in &ids[..2] {
                let session = st.sessions.get_mut(id).unwrap();
                let mut found = vibe_agents::term::PaneSearch::default();
                let t = session.terminal.as_ref().unwrap().lock().unwrap();
                found.update(t.grid(), "search", false, false).unwrap();
                session.display.global = Some(found);
            }
            save("log-highlights", &mut a)?;
            let st = &mut a.roster.pult.stage;
            for source in ["auth-retry", "search"] {
                let provenance = vibe_agents::transfer::Provenance {
                    terminal_title: Some(source.into()),
                    ..Default::default()
                };
                st.pocket
                    .capture(vibe_agents::transfer::Fragment::output(
                        "src/main.rs:88",
                        None,
                        provenance,
                    ))
                    .unwrap();
            }
            st.action("pocket", None);
            save("pocket", &mut a)?;
            for (shell, name) in [(true, "shell-presets"), (false, "prompt-presets")] {
                let st = &mut a.roster.pult.stage;
                st.sessions.get_mut(&ids[0]).unwrap().shell = shell;
                use vibe_settings::agents::{Kind, Origin, PresetScope};
                for (slot, kind, label) in [
                    ('а', Kind::ShellCommand, "cargo test"),
                    (
                        'б',
                        Kind::AgentPrompt,
                        lang.tr("Review changes", "Проверь изменения"),
                    ),
                ] {
                    st.slots.insert(
                        slot,
                        vibe_settings::agents::Preset {
                            slot,
                            kind,
                            label: label.into(),
                            text: label.into(),
                            id: label.into(),
                            scope: PresetScope::Global,
                            enter: Some(false),
                            origin: Origin::Project,
                        },
                    );
                }
                st.action("quick", None);
                save(name, &mut a)?;
            }
            a.roster.pult.stage.dialog = None;
            a.omni.search.content.clips.push(search_clip::clip(
                None,
                None,
                "search results".into(),
            ));
            send_key(&mut a, KeyCode::F(1), M::NONE);
            for c in "search".chars() {
                send_key(&mut a, KeyCode::Char(c), M::NONE);
            }
            for (category, name) in [
                (search_everywhere::Category::Log, "log-search"),
                (search_everywhere::Category::Clip, "clip-search"),
            ] {
                if let Some(i) = a.omni.search.tabs.iter().position(|v| *v == Some(category)) {
                    a.omni.search.mouse_tab(i);
                }
                save(name, &mut a)?;
            }
            a.omni.search.close();
            let home = tempfile::tempdir()?;
            let source = home.path().join("main.rs");
            std::fs::write(&source, "fn main() {\n    run_checks();\n}\n")?;
            agents_host::open_link(&mut a, source, 2, 5, 1);
            assert!(a.file_edit_open());
            save("origin-editor", &mut a)?;
            use ratatui_crossterm::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
            for row in 6..10 {
                let m = MouseEvent {
                    kind: MouseEventKind::Down(MouseButton::Left),
                    column: if tier == Tier::T0 { 8 } else { 4 },
                    row,
                    modifiers: M::NONE,
                };
                a.edit_event(&Event::Mouse(m), false);
                let b = frame(&mut a, 120, 36);
                let text = b.content.iter().map(|c| c.symbol()).collect::<String>();
                if text.contains(lang.tr("Absolute path", "Полный путь")) {
                    save("gutter", &mut a)?;
                    a.edit_event(&Event::Key(KeyEvent::new(KeyCode::Esc, M::NONE)), false);
                    break;
                }
            }
            a.edit_event(&Event::Key(KeyEvent::new(KeyCode::Left, M::ALT)), false);
            save("return", &mut a)?;
            let doc = home.path().join("guide.md");
            std::fs::write(
                &doc,
                "# Search\n\nCheck the retry path.\n\n```rust\nrun_checks();\n```\n",
            )?;
            let mut md = roster(std::path::Path::new("project"), 1);
            md.lang = lang;
            md.theme = Theme::new(PaletteName::RosePine, tier);
            md.navigate(Screen::Files, NavIntent::SingleFiles(doc.clone()));
            let _ = md.open_at(files_bridge::Origin::Files, doc, None);
            frame(&mut md, 120, 36);
            for key in [
                KeyEvent::new(KeyCode::F(3), M::NONE),
                KeyEvent::new(KeyCode::Char('e'), M::CONTROL),
            ] {
                md.edit_event(&Event::Key(key), false);
            }
            let b = frame(&mut md, 120, 36);
            for (row, line) in b.content.chunks_exact(120).enumerate() {
                let line = line.iter().map(|c| c.symbol()).collect::<String>();
                if let Some(at) = line.find("Check the retry path") {
                    let x = line[..at].chars().count() as u16;
                    for (kind, column) in [
                        (MouseEventKind::Down(MouseButton::Left), x),
                        (MouseEventKind::Drag(MouseButton::Left), x + 18),
                        (MouseEventKind::Up(MouseButton::Left), x + 18),
                    ] {
                        md.edit_event(
                            &Event::Mouse(MouseEvent {
                                kind,
                                column,
                                row: row as u16,
                                modifiers: M::NONE,
                            }),
                            false,
                        );
                    }
                    break;
                }
            }
            save("reading", &mut md)?;
            md.edit_event(
                &Event::Key(KeyEvent::new(KeyCode::Char('w'), M::NONE)),
                false,
            );
            if md.omni.search.content.message.is_some() {
                md.edit_event(&Event::Key(KeyEvent::new(KeyCode::F(10), M::NONE)), false);
                md.navigate(Screen::Agents, NavIntent::Plain);
                let st = &mut md.roster.pult.stage;
                st.sync(&md.roster.snapshot.rows);
                let id = st.order[0].clone();
                st.place(id, 1, false);
                save("reading-quote", &mut md)?;
            }
        }
    }
    Ok(())
}
