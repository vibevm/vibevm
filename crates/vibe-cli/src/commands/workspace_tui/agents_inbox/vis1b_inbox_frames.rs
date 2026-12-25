#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A09-inbox-and-search#inbox"
);
use super::super::{Screen, WorkspaceApp};
use super::*;
use crate::commands::tree::tui::theme::PaletteName;
use vibe_agents::Tier1Agent;
const NOW: u64 = 1_798_237_800_000;
fn fixture(zero: bool, l: UiLang) -> Inbox {
    use State::*;
    let mut i = Inbox {
        now: NOW,
        collapsed: 14,
        ..Default::default()
    };
    let mut add = |name: &str, state: State, secs: u64, summary: &str, kind: Option<AskKind>| {
        let mut r = tests::row(name, state, NOW - secs * 1000);
        r.ask_kind = kind;
        r.outcome = None;
        i.titles.insert(SetMember::agent(&r), name.into());
        let mut item = ActivityItem::new(EventId(format!("{name}-{secs}")), &r, r.received_ms);
        item.summary = Some(summary.into());
        if zero {
            item.read = true;
            i.day.recent.push(item);
            return;
        }
        if name == "auth-retry" {
            r.owner.provider = Some(Tier1Agent::Claude);
            i.info.insert(
                r.owner.id.clone(),
                ThreadInfo {
                    branch: "feat/auth-retry".into(),
                    ..Default::default()
                },
            );
            let d = &mut r.lead.details;
            d.tool_name = Some("Bash".into());
            d.last_assistant_message=Some("● Update src/auth/retry.rs\n  ⎿ Added 88 lines, removed 4 lines\n\n● Now I'll run the auth tests to confirm the retry path.".into());
            d.prompt = Some("Run the retry tests in the auth crate".into());
            d.tool_input = Some(
                l.tr(
                    "tree auth-retry · no network · writes to target/",
                    "дерево auth-retry · сеть нет · пишет в target/",
                )
                .into(),
            );
            for (turn, msg) in [
                ("7", "«The cap is off by one…»"),
                (
                    "8",
                    l.tr("test gives_up_after_6 failed", "тест gives_up_after_6 упал"),
                ),
            ] {
                let mut v = item.clone();
                v.turn_id = Some(turn.into());
                v.event_id = EventId(turn.into());
                v.summary = Some(msg.into());
                v.attention_state = if turn == "8" { Failed } else { Review };
                i.day.recent.push(v);
            }
        }
        item.read = state == Exited;
        i.rows.push(Row {
            item,
            live: Some(r),
            priority: true,
            section: match state {
                Asking => Section::Ask,
                Failed => Section::Failed,
                _ => Section::Review,
            },
        });
    };
    if zero {
        add(
            "docs-fix",
            Review,
            720,
            l.tr("PR #418 merged", "PR #418 слит"),
            None,
        );
        add(
            "auth-retry",
            Asking,
            1200,
            l.tr("allowed: cargo test", "разрешено: cargo test"),
            Some(AskKind::Permission),
        );
        add(
            "api-paging",
            Failed,
            2460,
            l.tr("CI fixed, tests green", "CI починен, тесты зелёные"),
            None,
        );
        for (name, p, secs, what) in [
            (
                "migrate-db",
                Tier1Agent::OpenCode,
                321,
                l.tr("editing schema.rs", "правит schema.rs"),
            ),
            ("bench-x", Tier1Agent::Codex, 62, "cargo bench -p wt"),
        ] {
            let mut r = tests::row(name, Working, NOW - secs * 1000);
            r.owner.provider = Some(p);
            r.lead.details.prompt = Some(what.into());
            i.titles.insert(SetMember::agent(&r), name.into());
            i.day.runners.push(r);
        }
        i.day.bars = [0, 1, 0, 2, 4, 3, 1, 0, 2, 5, 3, 2, 1, 0];
        i.day.wait = 72;
        i.day.prs = 3;
        i.day.fixed = 1;
        i.day.tasks = Some(2);
    } else {
        add(
            "auth-retry",
            Asking,
            42,
            "Bash: cargo test -p auth retry",
            Some(AskKind::Permission),
        );
        add(
            "ui-polish",
            Asking,
            190,
            "Which variant should stay: 1 or 2?",
            Some(AskKind::Question),
        );
        add(
            "refactor-feed",
            Asking,
            362,
            l.tr(
                "Merge worker branch #2? Tests green",
                "Слить ветку исполнителя №2? Тесты зелёные",
            ),
            None,
        );
        add(
            "api-paging",
            Failed,
            240,
            "job test: 3 failed · retry_pages_*",
            None,
        );
        add(
            "docs-fix",
            Review,
            720,
            l.tr(
                "PR #418 · tests green · +212 −40",
                "PR #418 · тесты зелёные · +212 −40",
            ),
            None,
        );
        add(
            "lint-sweep",
            Exited,
            1200,
            l.tr("12 clippy warnings fixed", "12 замечаний clippy исправлено"),
            None,
        );
    }
    i.day.recent.resize(14, i.day.recent[0].clone());
    i
}
pub(super) fn ansi(b: &Buffer) -> String {
    use ratatui_core::style::{Color, Modifier};
    use std::fmt::Write;
    let mut out = String::new();
    for row in b.content.chunks(b.area.width.into()) {
        let mut prev = None;
        for cell in row {
            let style = (cell.fg, cell.bg, cell.modifier);
            if prev != Some(style) {
                out.push_str("\x1b[0m");
                if style.2.contains(Modifier::BOLD) {
                    out.push_str("\x1b[1m");
                }
                for (code, color) in [(38, style.0), (48, style.1)] {
                    if let Color::Rgb(r, g, b) = color {
                        write!(out, "\x1b[{code};2;{r};{g};{b}m").unwrap();
                    }
                }
                prev = Some(style);
            }
            out.push_str(cell.symbol());
        }
        out.push_str("\x1b[0m\n");
    }
    out
}
#[test]
fn inbox_frames() {
    use Tier::*;
    use UiLang::*;
    for (zero, prefix) in [(false, "03-inbox"), (true, "04-inbox-zero")] {
        for (l, tier, w, h, tag) in [
            (Ru, T3, 120, 36, "ru-T3"),
            (En, T3, 120, 36, "en-T3"),
            (Ru, T0, 120, 36, "ru-T0"),
            (Ru, T3, 64, 24, "ru-T3"),
        ] {
            let mut app = WorkspaceApp::new(Screen::Agents, None, std::env::temp_dir(), None, true);
            app.lang = l;
            app.theme = Theme::new(PaletteName::MisanthropicDark, tier);
            app.roster.fixture = true;
            app.roster.inbox_active = true;
            let i = fixture(zero, l);
            app.roster.snapshot.rows = i
                .rows
                .iter()
                .filter(|r| r.asking())
                .filter_map(|v| v.live.clone())
                .collect();
            let mut b = Buffer::empty(Rect::new(0, 0, w, h));
            b.set_style(b.area, app.theme.base());
            let top = app.chrome_height_for(w);
            app.draw_chrome(Rect::new(0, 0, w, top), &mut b);
            draw(
                Rect::new(0, top, w, h - top),
                &mut b,
                &i,
                &app.theme,
                l,
                None,
            );
            let text = ansi(&b);
            if let Some(dir) = std::env::var_os("VIS1_FRAMES_DIR") {
                std::fs::write(
                    std::path::PathBuf::from(dir).join(format!("{prefix}-{tag}-{w}x{h}.ansi")),
                    text,
                )
                .unwrap();
            }
            let screen: String = b.content.iter().map(|c| c.symbol()).collect();
            assert!(screen.contains(if zero {
                l.tr("All caught up", "Всё разобрано")
            } else {
                "auth-retry"
            }));
            if zero {
                assert!(screen.contains("migrate-db") && screen.contains("bench-x"));
                assert!(!screen.contains(l.tr("NEEDS ANSWER", "НУЖЕН ОТВЕТ")));
            }
            if w == 120 {
                assert!(screen.contains(if zero { "1:12" } else { "0:42" }));
            }
        }
    }
}
mod render_tests {
    use super::*;
    use crate::commands::tree::tui::theme::PaletteName;
    use vibe_agents::{
        PaneOwner, StatusEngine, StatusEvent, WorkspaceRef,
        attention::{Context, Router},
    };

    fn make_row(id: &str, state: State, t: u64) -> AgentStatusRecord {
        let mut e = StatusEngine::default();
        assert!(e.register(
            PaneOwner {
                id: id.into(),
                workspace: WorkspaceRef {
                    host: "local".into(),
                    worktree_id: "tree".into(),
                },
                provider: None,
                pid: None,
                session_id: None,
                launch_token: "launch".into(),
                structured: false,
                local: true,
            },
            t,
        ));
        let mut r = e.snapshot().rows.remove(0);
        r.attention_state = state;
        r.state_started_ms = t;
        r.received_ms = t;
        r.unseen = true;
        r
    }

    #[test]
    fn turn_permission_then_stop_renders_one_done_row_and_keeps_item_own_text() {
        let tmp = tempfile::tempdir().unwrap();
        let marks_path = tmp.path().join("marks.json");
        let mut marks = ActivityMarksStore::default();
        let mut router = Router::default();
        let mut inbox = Inbox::default();
        let theme = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
        let area = Rect::new(0, 0, 120, 22);
        let mut agent = make_row("claude", State::Working, 10);
        inbox
            .titles
            .insert(SetMember::agent(&agent), "claude".into());
        marks
            .record_event(
                &mut router,
                &StatusEvent::Upsert(Box::new(agent.clone())),
                EventId("e-work".into()),
                Context::default(),
                10,
                &marks_path,
            )
            .unwrap();
        agent.attention_state = State::Asking;
        agent.ask_kind = Some(AskKind::Permission);
        agent.lead.details.interactive_prompt =
            Some(r#"{"approval":{"tool":"Read","summary":"src/main.rs"}}"#.into());
        marks
            .record_event(
                &mut router,
                &StatusEvent::Upsert(Box::new(agent.clone())),
                EventId("e-ask".into()),
                Context::default(),
                20,
                &marks_path,
            )
            .unwrap();
        let ask_snap = StatusSnapshot {
            rows: vec![agent.clone()],
        };
        inbox.refresh(&ask_snap, &marks, None, 25);
        assert_eq!(inbox.rows.len(), 1);
        for (lang, wait_label, perm_text) in [
            (
                UiLang::Ru,
                "разрешение",
                "Просит разрешение: Read src/main.rs",
            ),
            (
                UiLang::En,
                "permission",
                "Asks permission: Read src/main.rs",
            ),
        ] {
            let mut buf = Buffer::empty(area);
            draw(area, &mut buf, &inbox, &theme, lang, None);
            let screen: String = buf.content().iter().map(|c| c.symbol()).collect();
            assert!(screen.contains(wait_label), "{screen}");
            assert!(screen.contains(perm_text), "{screen}");
            assert!(!screen.contains('{'), "{screen}");
        }
        agent.attention_state = State::Review;
        agent.ask_kind = None;
        agent.outcome = Some(TurnOutcome::Success);
        agent.lead.details.interactive_prompt = None;
        agent.lead.details.last_assistant_message = Some("Checks passed".into());
        marks
            .record_event(
                &mut router,
                &StatusEvent::Upsert(Box::new(agent.clone())),
                EventId("e-stop".into()),
                Context::default(),
                30,
                &marks_path,
            )
            .unwrap();
        let done_snap = StatusSnapshot {
            rows: vec![agent.clone()],
        };
        inbox.refresh(&done_snap, &marks, None, 35);
        assert_eq!(inbox.rows.len(), 1, "completed turn must yield 1 row");
        for (lang, sec, status) in [
            (UiLang::Ru, "ГОТОВО", "к проверке"),
            (UiLang::En, "DONE", "for review"),
        ] {
            let mut buf = Buffer::empty(area);
            draw(area, &mut buf, &inbox, &theme, lang, None);
            let screen: String = buf.content().iter().map(|c| c.symbol()).collect();
            assert!(screen.contains(sec), "{screen}");
            assert_eq!(screen.matches(status).count(), 1, "{screen}");
            assert!(screen.contains("Checks passed"), "{screen}");
            assert!(!screen.contains("Read src/main.rs"), "{screen}");
        }
        let mut prior_fail = agent.clone();
        prior_fail.attention_state = State::Failed;
        prior_fail.outcome = Some(TurnOutcome::Failure);
        prior_fail.lead.details.last_assistant_message = Some("Build broke earlier".into());
        marks.insert(ActivityItem::new(EventId("e-fail".into()), &prior_fail, 15));
        inbox.refresh(&done_snap, &marks, None, 40);
        assert_eq!(inbox.rows.len(), 2);
        let mut buf = Buffer::empty(area);
        draw(area, &mut buf, &inbox, &theme, UiLang::Ru, None);
        let screen: String = buf.content().iter().map(|c| c.symbol()).collect();
        assert!(
            screen.contains("упал") && screen.contains("Build broke earlier"),
            "{screen}"
        );
        assert_eq!(screen.matches("к проверке").count(), 1, "{screen}");
        assert_eq!(screen.matches("Build broke earlier").count(), 1, "{screen}");
        assert_eq!(screen.matches("Checks passed").count(), 2, "{screen}");
    }
}
