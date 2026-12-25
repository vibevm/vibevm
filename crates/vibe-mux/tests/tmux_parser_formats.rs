use vibe_mux::{
    bus::{
        commands::COMMANDS,
        formats::FormatContext,
        parser::parse,
        target::{Selector, Target},
    },
    model::{MuxState, Pane},
    protocol::{PaneId, SessionId, WindowId},
};

#[test]
fn command_surface() {
    let rows = [
        "new-session new",
        "attach-session attach",
        "detach-client detach",
        "kill-session",
        "kill-server",
        "has-session has",
        "list-sessions ls",
        "rename-session rename",
        "switch-client switchc",
        "list-clients lsc",
        "refresh-client refresh",
        "start-server start",
        "new-window neww",
        "kill-window killw",
        "list-windows lsw",
        "select-window selectw",
        "next-window next",
        "previous-window prev",
        "last-window last",
        "rename-window renamew",
        "move-window movew",
        "swap-window swapw",
        "resize-window resizew",
        "select-layout selectl",
        "split-window splitw",
        "kill-pane killp",
        "list-panes lsp",
        "copy-mode",
        "toggle-fixed-size",
        "toggle-floating",
        "minimize-window",
        "restore-window",
        "select-pane selectp",
        "last-pane lastp",
        "resize-pane resizep",
        "swap-pane swapp",
        "break-pane breakp",
        "join-pane joinp",
        "rotate-window rotatew",
        "capture-pane capturep",
        "send-keys send",
        "send-prefix",
        "display-panes displayp",
        "respawn-pane respawnp",
        "set-option set",
        "show-options show",
        "display-message display",
        "list-keys lsk",
        "set-buffer setb",
        "list-buffers lsb",
        "show-buffer showb",
        "paste-buffer pasteb",
        "delete-buffer deleteb",
        "show-environment showenv",
        "set-environment setenv",
    ];
    assert_eq!(rows.len(), COMMANDS.len());
    for row in rows {
        let canonical = row.split_whitespace().next().unwrap();
        for name in row.split_whitespace() {
            let parsed = parse(name).unwrap();
            let spec = parsed.commands[0].spec;
            assert_eq!(spec.name, canonical);
            assert!(!spec.switches.chars().any(|c| spec.values.contains(c)));
        }
    }
}

#[test]
fn invocation_and_quoting() {
    let cmd = parse(r#"tmux -L sock -f 'a file' new -dPs 'my session' -F '#{session_id}';send -l "a;b" '' x\ y a\;b 'a'"b";"#).unwrap();
    assert_eq!(cmd.socket_name.as_deref(), Some("sock"));
    assert_eq!(cmd.config.as_deref(), Some("a file"));
    assert_eq!(cmd.commands.len(), 2);
    let new = &cmd.commands[0];
    assert!(new.has('d') && new.has('P'));
    assert_eq!(new.value('s'), Some("my session"));
    assert_eq!(new.value('F'), Some("#{session_id}"));
    assert_eq!(cmd.commands[1].args, ["a;b", "", "x y", "a;b", "ab"]);
    assert_eq!(
        parse("-S /tmp/s a -r").unwrap().socket_path.as_deref(),
        Some("/tmp/s")
    );
    assert_eq!(parse("send -- -x").unwrap().commands[0].args, ["-x"]);
}

#[test]
fn overloaded_flags() {
    let invocation = parse("splitw -hZ -p 25 -t %2; splitw -vl 8; capturep -eJp -S -80 -E -; set -gwpou @key; refresh-client -C 80x24; breakp -W -s %3 -t dev:1; resizew -x90 -y30").unwrap();
    let c = invocation.commands;
    assert!(c[0].has('h') && c[0].has('Z'));
    assert_eq!(c[0].value('p'), Some("25"));
    assert_eq!(c[1].value('l'), Some("8"));
    assert!(c[2].has('p') && c[2].has('J') && c[2].has('e'));
    assert_eq!(c[2].value('S'), Some("-80"));
    assert_eq!(c[2].value('E'), Some("-"));
    assert_eq!(c[3].args, ["@key"]);
    assert_eq!(c[4].value('C'), Some("80x24"));
    assert!(c[5].has('W'));
    assert_eq!(
        c[5].target('s').unwrap(),
        Some(Target::Bare(Selector::Pane(PaneId(3))))
    );
    assert_eq!(c[5].target('t').unwrap(), Some("dev:1".parse().unwrap()));
    assert_eq!(c[6].value('y'), Some("30"));
    for key in ['U', 'D', 'L', 'R'] {
        let cmd = parse(&format!("resizep -{key} 3")).unwrap();
        assert_eq!(cmd.commands[0].args, ["3"]);
    }
}

#[test]
fn rejects_invalid_commands() {
    for bad in [
        "",
        "unknown",
        "ls; ; n",
        "ls -z",
        "send 'x",
        "send \"",
        "send \\",
        "splitw -t",
        "-L",
        "refresh -C 0x4",
        "refresh -C 42",
    ] {
        assert!(parse(bad).is_err(), "{bad}");
    }
}

#[test]
fn selectors() {
    use Selector::*;
    for (text, selector) in [
        ("$1", Session(SessionId(1))),
        ("@2", Window(WindowId(2))),
        ("%3", Pane(PaneId(3))),
        ("=1", Exact("1".into())),
        ("{top}", Top),
        ("{bottom}", Bottom),
        ("{left}", Left),
        ("{right}", Right),
        ("{last}", Last),
        ("{next}", Next),
        ("{previous}", Previous),
        ("{marked}", Marked),
    ] {
        assert_eq!(text.parse(), Ok(Target::Bare(selector)));
    }
    for (text, session, window, pane) in [
        (
            "dev:edit.1",
            Some(Name("dev".into())),
            Some(Name("edit".into())),
            Some(Index(1)),
        ),
        (":=work", None, Some(Exact("work".into())), None),
        (".{next}", None, None, Some(Next)),
        (
            "$1:@2.%3",
            Some(Session(SessionId(1))),
            Some(Window(WindowId(2))),
            Some(Pane(PaneId(3))),
        ),
    ] {
        assert_eq!(
            text.parse(),
            Ok(Target::Qualified {
                session,
                window,
                pane
            })
        );
    }
    for invalid in [
        "",
        "$",
        "@abc",
        "%-1",
        "=",
        "{bad}",
        "s:w.1.2",
        "s::w",
        "s:%2",
        "%18446744073709551616",
    ] {
        assert!(invalid.parse::<Target>().is_err(), "{invalid}");
    }
}

#[test]
fn expressions() {
    let mut ctx = FormatContext::default();
    ctx.set("session_name", "héllo");
    ctx.set("@tag", "hi");
    ctx.set("pane_active", 1);
    assert_eq!(
        ctx.expand("#{?pane_active,#{?#{==:#{@tag},hi},ok,no},off}"),
        "ok"
    );
    assert_eq!(ctx.expand("#{?missing,no,yes#, indeed}"), "yes, indeed");
    assert_eq!(
        ctx.expand("#{&&:#{!=:a,b},#{||:0,1}}/#{==:a,b}/#{||:0,0}"),
        "1/0/0"
    );
    assert_eq!(
        ctx.expand("#{=2:session_name}:#{=-3:session_name}"),
        "hé:llo"
    );
    assert_eq!(ctx.expand("#{p4:@tag}|#{p-4:@tag}"), "hi  |  hi");
    assert_eq!(ctx.expand("#{s/l/r/:session_name}"), "hérro");
    assert_eq!(ctx.expand("## #{missing} #{open"), "#  #{open");
    ctx.set("@tag", "#{session_name}");
    assert_eq!(ctx.expand("#{@tag}"), "#{session_name}");
}

#[test]
fn snapshot_and_projection() {
    let mut state = MuxState::default();
    let (s, w, p) = (SessionId(1), WindowId(2), PaneId(3));
    state.create_session(s, "dev".into(), false);
    let mut pane = Pane::new(w);
    pane.minimized = true;
    pane.title = "editor".into();
    state.panes.insert(p, pane);
    let mut ctx = FormatContext::from_snapshot(&state.snapshot(), s, w, p, None);
    assert_eq!(ctx.expand("#{session_id}:#{session_name}:#{session_windows}:#{session_attached}:#{pane_id}:#{pane_title}"),"$1:dev:0:0:%3:editor");
    ctx.set("vibemux_desktop_mode", "tile");
    ctx.set("vibemux_size_class", "tiny");
    ctx.set("vibemux_stack_count", 2);
    ctx.set("vibemux_grid_id", 7);
    assert_eq!(ctx.expand("#{vibemux_desktop_mode} #{vibemux_pane_minimized} #{vibemux_pane_floating} #{vibemux_pane_fixed_size} #{vibemux_size_class} #{vibemux_stack_count} #{vibemux_grid_id}"),"tile 1 0 0 tiny 2 7");
}

#[test]
fn command_resolution() {
    assert_eq!(parse("a").unwrap().commands[0].spec.name, "attach-session");
    assert_eq!(parse("missing").unwrap_err(), "unknown command: missing");
    assert_eq!(parse("new").unwrap().commands[0].spec.name, "new-session");
    assert!(!COMMANDS.iter().any(|s| s.aliases.contains(&"a")));
    for (input, candidates) in [
        ("n", "new-session, new-window, next-window"),
        ("p", "paste-buffer, previous-window"),
        (
            "l",
            "last-pane, last-window, list-buffers, list-clients, list-keys, list-panes, list-sessions, list-windows",
        ),
    ] {
        assert_eq!(
            parse(input).unwrap_err(),
            format!("ambiguous command: {input}, could be: {candidates}")
        );
    }
}

#[test]
fn fixed_size_format_tracks_only_the_target_pane() {
    use vibe_mux::{
        bus::CommandBus,
        model::Window,
        protocol::{BusCommand, CommandResult, Size},
        wm::{ArrangementIntention, DesktopIntention, split::SplitNode},
    };
    let mut state = MuxState::default();
    let (window, pane) = (WindowId(1), PaneId(2));
    state.windows.insert(
        window,
        Window::new(
            "desk".into(),
            ArrangementIntention::new(DesktopIntention::Tiled(SplitNode::Leaf(pane.0))),
            pane,
            &Default::default(),
        ),
    );
    state.panes.insert(pane, Pane::new(window));
    let before = state.windows[&window].sizing().size();
    let size = Size { cols: 51, rows: 18 };
    for expected in [Some(size), None] {
        assert!(matches!(
            state.dispatch(
                BusCommand::ToggleFixedSize { window, pane, size },
                std::time::Instant::now()
            ),
            CommandResult::Ok
        ));
        let ctx = FormatContext::from_snapshot(&state.snapshot(), SessionId(1), window, pane, None);
        assert_eq!(
            ctx.expand("#{vibemux_pane_fixed_size}"),
            if expected.is_some() { "1" } else { "0" }
        );
        assert_eq!(state.panes[&pane].fixed_size, expected);
        assert_eq!(state.windows[&window].sizing().size(), before);
    }
}
