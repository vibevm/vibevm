#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::theme::{PaletteName, Tier};
use Status::*;
use agents_pult::consent_modal::Review;
pub(in super::super) fn vis1c(l: UiLang) -> ViewState {
    let mut state = fixture(l);
    state.offline.push("jira".into());
    state.rows[0].tree = "wt5".into();
    state.rows[0].prompt = l.tr("Investigate the failure", "Разбери ошибку").into();
    state.rows.push(
        forge::project(&serde_json::json!({
            "source":"github", "repo":"demo/client", "kind":"issue", "number":427,
            "title":l.tr("Update client docs", "Обновить документацию клиента"), "assigned":true
        }))
        .unwrap(),
    );
    for (item, title) in [
        (431, l.tr("Add smoke tests", "Добавить дымовые тесты")),
        (
            432,
            l.tr("Review storage limits", "Проверить лимиты хранилища"),
        ),
        (433, l.tr("Update schemas", "Обновить схемы")),
        (434, l.tr("Review query plan", "Проверить план запроса")),
    ] {
        state.rows.push(Row {
            source: l.tr("Local", "Локальные").into(),
            task: Task {
                id: format!("task_{item}"),
                item,
                title: title.into(),
                status: InProgress,
                ..Default::default()
            },
            ..Default::default()
        });
    }
    assert_eq!(state.count(), 12);
    state
}

fn fixture(l: UiLang) -> ViewState {
    let mut rows = vec![];
    for (item, title, labels, age, status, note) in [
        (
            418,
            l.tr(
                "db::retry fails once in 20 runs",
                "db::retry падает раз в 20 прогонов",
            ),
            "bug  ci",
            l.tr("2h", "2 ч"),
            Scheduled,
            "",
        ),
        (
            421,
            l.tr("Token cache not invalidated", "Кэш токенов не сбрасывается"),
            "auth",
            l.tr("5h", "5 ч"),
            Scheduled,
            "",
        ),
        (
            88,
            l.tr(
                "Terraform: network module to 1.9",
                "Terraform: модуль сети на 1.9",
            ),
            "",
            l.tr("yesterday", "вчера"),
            Scheduled,
            "infra · GitLab",
        ),
        (
            412,
            l.tr("Backoff in auth", "Повторы с задержкой в auth"),
            "",
            "0:42",
            WaitingForYou,
            l.tr("◆ auth-retry · waiting for you", "◆ auth-retry · ждёт вас"),
        ),
        (
            405,
            l.tr("Orders schema migration", "Миграция схемы заказов"),
            "",
            "5:21",
            InProgress,
            l.tr(
                "migrate-db · editing schema.rs",
                "migrate-db · правит schema.rs",
            ),
        ),
        (
            399,
            l.tr("Connection pool benchmarks", "Бенчмарки пула соединений"),
            "",
            "1:02",
            InProgress,
            "bench-x · cargo bench",
        ),
        (
            396,
            l.tr("Retry documentation", "Документация по ретраям"),
            "",
            "12m",
            Done,
            l.tr("✓ docs-fix · PR #430 ready", "✓ docs-fix · PR #430 готов"),
        ),
        (
            391,
            l.tr("Old migration", "Старая миграция"),
            "",
            "",
            Cancelled,
            "",
        ),
    ] {
        rows.push(Row {
            task: Task {
                item,
                id: format!("task_{item}"),
                title: title.into(),
                status,
                note: (!note.is_empty()).then(|| note.into()),
                ..Default::default()
            },
            source: match item {
                88 => "GitLab infra",
                405 => l.tr("Local", "Локальные"),
                _ => "GitHub vibevm",
            }
            .into(),
            labels: labels.into(),
            age: age.into(),
            ..Default::default()
        })
    }
    rows[0].task.brief=l.tr("The db::retry test sometimes times out\non CI. Pool wait may be shorter than\nseven attempts with backoff.\nLog: CI #4121, lines 880–940.","Тест db::retry иногда падает на CI\nс таймаутом. Похоже, ожидание пула меньше,\nчем 7 попыток с задержкой.\nЛог: CI #4121, строки 880–940.").into();
    rows[0].linked = l
        .tr("CI #4121 ×  #412 related", "CI #4121 ×  #412 похоже")
        .into();
    rows[0].branch = "fix/db-retry-418".into();
    rows[1].task.dependencies.push("task_412".into());
    rows[1].suffix = "waiting on #412".into();
    rows[3].gate = l
        .tr("Choose retry policy", "Выберите стратегию повторов")
        .into();
    ViewState {
        rows,
        ..Default::default()
    }
}
fn frame(app: &mut WorkspaceApp) -> Buffer {
    let mut b = Buffer::empty(Rect::new(0, 0, 120, 36));
    let h = app.chrome_height_for(120);
    app.draw_chrome(Rect::new(0, 0, 120, h), &mut b);
    app.roster
        .draw(Rect::new(0, h, 120, 36 - h), &mut b, &app.theme, app.lang);
    b
}
fn plain(b: &Buffer) -> String {
    b.content.iter().map(|c| c.symbol()).collect()
}
fn export(b: &Buffer, name: &str) -> anyhow::Result<()> {
    if std::env::var_os("W4_REVIEW_ONLY").is_some()
        && !["03-", "04-", "05-"]
            .iter()
            .any(|prefix| name.starts_with(prefix))
    {
        return Ok(());
    }
    if let Some(dir) = std::env::var_os("W4_FRAMES_DIR") {
        std::fs::create_dir_all(&dir)?;
        std::fs::write(PathBuf::from(dir).join(format!("{name}.ansi")), ansi(b))?;
    }
    Ok(())
}
#[test]
fn frames_and_export() -> anyhow::Result<()> {
    let tmp = tempfile::tempdir()?;
    for l in [UiLang::Ru, UiLang::En] {
        for tier in [Tier::T3, Tier::T0] {
            let mut app = WorkspaceApp::new(Screen::Agents, None, tmp.path().into(), None, true);
            app.lang = l;
            app.offline = false;
            app.theme = Theme::new(PaletteName::MisanthropicDark, tier);
            app.roster.fixture = true;
            app.roster.tasks = fixture(l);
            app.agent_input(KeyEvent::new(K::Char('3'), M::SHIFT), false);
            assert!(app.roster.tasks_active);
            let list = frame(&mut app);
            assert!(plain(&list).contains("db::retry"));
            assert!(plain(&list).contains(l.tr("Search tasks", "Поиск задач")));
            app.roster.tasks.expanded = true;
            app.agent_input(KeyEvent::new(K::Char('2'), M::NONE), false);
            assert_eq!(app.roster.tasks.mode, 1);
            app.roster.tasks.expanded = false;
            export(
                &list,
                &format!("19-tasks-{}-{tier:?}-120x36", l.tr("en", "ru")),
            )?;
            app.agent_input(KeyEvent::new(K::Tab, M::NONE), false);
            let graph = frame(&mut app);
            let text = plain(&graph);
            for r in &app.roster.tasks.rows {
                assert!(text.contains(r.status(l)), "{text}");
            }
            assert!(text.contains("#412"));
            assert_eq!(app.roster.tasks.mode, 3);
            for (key, mode) in [('m', 0), ('ь', 1), ('m', 2), ('ь', 3)] {
                app.agent_input(KeyEvent::new(K::Char(key), M::NONE), false);
                assert_eq!(app.roster.tasks.mode, mode);
                assert!(plain(&frame(&mut app)).contains("#418"));
            }
            app.agent_input(KeyEvent::new(K::Tab, M::NONE), false);
            assert!(plain(&frame(&mut app)).contains("#418"));
            if l != UiLang::Ru || tier != Tier::T3 {
                continue;
            }
            export(&list, "01-tasks-list-ru-T3-120x36")?;
            export(&graph, "02-tasks-graph-5status-ru-T3-120x36")?;
            app.agent_input(KeyEvent::new(K::Char('2'), M::SHIFT), false);
            app.roster.decisions.replace(vec![
                json!({"type":"gate", "task":"#412", "question":"Выберите стратегию повторов",
                    "task_title":"Повторы с задержкой в auth",
                    "body":"auth-retry добавил задержку между попытками и запустил тесты.",
                    "command":"cargo test -p auth retry", "branch":"fix/auth-retry-412",
                    "files":["auth/src/retry.rs", "auth/tests/retry.rs"],
                    "reason":"Истекло время ожидания. Для продолжения нужна стратегия повторов.",
                    "options":["Повторить через 30 с","Остановить"]}),
                json!({"type":"approval","prompt":"cargo test -p auth","dispatch":"auth-retry","session_offered":true}),
                json!({"type":"question","subject":"Какую ветку проверить?"})]);
            let inbox = frame(&mut app);
            let text = plain(&inbox);
            assert!(text.contains("cargo test -p auth retry") && text.contains("Нужен ответ: 3"));
            assert!(text.contains("1  Повторить") && !text.contains("Выберите разрешение"));
            app.agent_input(KeyEvent::new(K::Down, M::NONE), false);
            assert!(text.contains("нужно ваше решение"));
            assert!(!text.contains("Какую ветку проверить?") && !text.contains("Разрешение ·"));
            let permission = plain(&frame(&mut app));
            assert!(
                permission.contains("1  Да")
                    && permission.contains("2  Всегда")
                    && permission.contains("3  Нет")
            );
            assert!(!permission.contains("1  Повторить"));
            export(&inbox, "03-inbox-gate-approval-ru-T3-120x36")?;
            app.agent_input(KeyEvent::new(K::Char('1'), M::SHIFT), false);
            let _ = frame(&mut app);
            let hooks = agents_pult::consent_modal::ConsentModal::new(
                vibe_agents::hooks::installer::plan_install(
                    Path::new("/home/dev"),
                    Path::new("/home/dev/.vibe"),
                    &[Tier1Agent::Qwen],
                ),
            );
            app.roster.pult.consent = Some(hooks);
            let consent = frame(&mut app);
            let text = plain(&consent);
            assert!(text.contains("Enter — отмена · Tab — к кнопке · Esc — отмена"));
            assert!(text.contains("plan_hash") && text.contains("PgUp/PgDn — весь файл"));
            assert!(text.contains("+   \"hooks\": {") && !text.contains("+ hooks {"));
            export(&consent, "04-consent-foreign-files-ru-T3-120x36")?;
            app.roster.pult.consent = None;
            let review = Review::script(
                ".vibe/agents/workspace.toml",
                "cargo check --locked\ncargo test -p auth",
            );
            app.roster.pult.review = Some(review);
            let b = frame(&mut app);
            app.roster.pult.review = None;
            let text = plain(&b);
            assert!(text.contains("script_hash") && text.contains("1  cargo check --locked"));
            assert!(text.contains("2  cargo test -p auth") && !text.contains(r"\n"));
            export(&b, "05-trust-script-diff-ru-T3-120x36")?;
            let p = &mut app.roster.pult;
            p.crew.snapshot = json!({"known":true,"managed_by":[{"party":"release"}],"managing":[{"party":"auth-retry","task":{"title":"#412 Повторы"}},{"party":"migrate-db","task":{"title":"#405 Схема"}},{"party":"bench-x","task":{"title":"#399 Бенчмарки"}},{"party":"docs-fix","task":{"title":"#396 Документация"}}],"talking_with":[{"party":"review"}]});
            for c in ['i', 't', 't'] {
                assert!(p.crew_key(KeyEvent::new(K::Char(c), M::NONE)))
            }
            let team = frame(&mut app);
            assert!(plain(&team).contains("Сетка"));
            export(&team, "06-inspector-crew-team-grid-ru-T3-120x36")?;
        }
    }
    Ok(())
}
#[test]
fn engine_gate_and_dependency() -> anyhow::Result<()> {
    let e = Engine::memory()?;
    let a = Actor {
        session: "owner",
        person: true,
    };
    e.call(
        a,
        "run_create",
        &json!({"objective":"test","request":"run"}),
    )?;
    let t = e.call(a, "task_create", &json!({"brief":"one","request":"one"}))?;
    e.call(
        a,
        "task_create",
        &json!({"brief":"two","dependencies":[t["id"]],"request":"two"}),
    )?;
    e.call(
        a,
        "gate_create",
        &json!({"question":"ready?","task":t["id"],"options":["yes","no"],"request":"gate"}),
    )?;
    let (rows, pending) = load(&e)?;
    assert_eq!(rows[0].task.status, WaitingForYou);
    assert_eq!(rows[1].suffix, "waiting on #1");
    assert_eq!(pending.len(), 1);
    Ok(())
}
// Serialize existing buffer styles; this codec never chooses UI colors.
fn ansi(b: &Buffer) -> String {
    use ratatui_core::style::{Color as C, Modifier};
    fn color(prefix: u8, c: C) -> String {
        let n = match c {
            C::Reset => return String::new(),
            C::Rgb(r, g, b) => return format!("\x1b[{prefix};2;{r};{g};{b}m"),
            C::Indexed(n) => n,
            C::Black => 0,
            C::Red => 1,
            C::Green => 2,
            C::Yellow => 3,
            C::Blue => 4,
            C::Magenta => 5,
            C::Cyan => 6,
            C::Gray => 7,
            C::DarkGray => 8,
            C::LightRed => 9,
            C::LightGreen => 10,
            C::LightYellow => 11,
            C::LightBlue => 12,
            C::LightMagenta => 13,
            C::LightCyan => 14,
            C::White => 15,
        };
        format!("\x1b[{prefix};5;{n}m")
    }
    let mut out = String::new();
    for row in b.content.chunks_exact(b.area.width as usize) {
        for cell in row {
            out.push_str("\x1b[0m");
            out.push_str(&color(38, cell.fg));
            out.push_str(&color(48, cell.bg));
            for (m, a) in [
                (Modifier::BOLD, 1),
                (Modifier::REVERSED, 7),
                (Modifier::UNDERLINED, 4),
            ] {
                if cell.modifier.contains(m) {
                    out.push_str(&format!("\x1b[{a}m"));
                }
            }
            out.push_str(cell.symbol());
        }
        out.push_str("\x1b[0m\n");
    }
    out
}

fn visible_sources(setting: &str) -> Vec<String> {
    let mut raw = vibe_settings::loader::LayeredRaw::new();
    raw.l1 = format!("[agents.tasks]\n{setting}").parse().unwrap();
    let mut view = ViewState::default();
    for (source, pr) in [("github", false), ("github", true), ("linear", false)] {
        view.rows.push(Row {
            source: source.into(),
            tracker: Tracker {
                pr,
                review: pr,
                mine: true,
                repo: if pr { "a" } else { "b" }.into(),
                team: "ENG".into(),
            },
            ..Default::default()
        });
    }
    view.defaults(&raw);
    view.visible().iter().map(|r| r.source.clone()).collect()
}
#[test]
// effect-witness: SET-TASKS-DEFAULT-SOURCE
fn default_source_limits_rows() {
    assert_eq!(visible_sources(r#"default_source="linear""#), ["linear"]);
}
#[test]
// effect-witness: SET-TASKS-DEFAULT-FILTER-SELECTIONS
fn status_filters_rows() {
    assert_eq!(
        visible_sources(
            r#"default_source="github"
default_filter_selections={repos=["a"]}"#
        ),
        ["github"]
    );
    assert!(
        visible_sources(
            r#"default_source="linear"
default_filter_selections={teams=["OPS"]}"#
        )
        .is_empty()
    );
}
#[test]
// effect-witness: SET-TASKS-DEFAULT-VIEW-PRESET
fn preset_changes_row_order() {
    for preset in ["all", "issues", "prs", "my-issues", "my-prs", "review"] {
        assert_eq!(
            visible_sources(&format!(
                r#"default_source="github"
default_view_preset="{preset}""#
            ))
            .len(),
            if preset == "all" { 2 } else { 1 }
        );
    }
}
