#![deny(unsafe_code)]
use super::*;
const LOCAL: [&str; 6] = [
    "direct_keys",
    "tmux_shim",
    "launch.show",
    "theme",
    "restore.program",
    "restore.allow_list",
];
#[derive(Default)]
pub(crate) struct Editor {
    origins: BTreeMap<String, (String, String)>,
    values: BTreeMap<String, String>,
    index: usize,
    edit: Option<String>,
    error: String,
    filter: String,
    filtering: bool,
}
impl Editor {
    pub(in crate::output::views) fn origin(&self, key: &str, default: &str) -> Option<&str> {
        if let Some((_, source)) = self.origins.get(key)
            && source != "default"
        {
            return Some(source);
        }
        self.values
            .get(key)
            .filter(|v| v.as_str() != default)
            .map(|_| "runtime")
    }
    // Older relays do not return an option table for the annotated request.
    pub(super) fn seed(&mut self, opts: &vibe_mux::model::OptionStore) {
        for (k, _) in vibe_mux::model::options::list_all() {
            self.values
                .entry(k.into())
                .or_insert_with(|| opts.value(k).into());
        }
    }
    pub(in crate::output::views) fn restore(&mut self) {
        self.filter = "restore.program".into();
        self.index = 0;
        self.filtering = false;
        self.edit = None;
    }
    pub fn load(&mut self, text: &str) {
        if text.starts_with("Error:") {
            self.error = text.into();
            return;
        }
        self.origins.clear();
        self.values = text
            .lines()
            .filter_map(|line| {
                let mut fields = line.splitn(3, '\t');
                if let (Some(scope), Some(source), Some(rest)) =
                    (fields.next(), fields.next(), fields.next())
                    && matches!(scope, "-g" | "-s" | "-w" | "-p")
                {
                    let (key, value) = rest.split_once(' ')?;
                    self.origins
                        .insert(key.into(), (scope.into(), source.into()));
                    Some((key, value))
                } else {
                    line.split_once(' ')
                }
            })
            .map(|(k, v)| (k.into(), v.into()))
            .collect();
        self.error.clear();
    }
}
impl Views {
    pub(in crate::output::views) fn save_extra(
        &mut self,
        key: &str,
        text: &str,
    ) -> Result<(), String> {
        use serde_json::json;
        let value = match key {
            "direct_keys" | "tmux_shim" => json!(text.parse::<bool>().map_err(|_| "true / false")?),
            "theme" if matches!(text, "system" | "dark" | "light") => json!(text),
            "theme" => return Err("Invalid vibemux.theme: expected system, dark or light".into()),
            "launch.show" if matches!(text, "terminal" | "all") => json!(text),
            "restore.program" if text.is_empty() || vibe_settings::vibemux::executable(text) => {
                json!(text)
            }
            "restore.program" => return Err("Invalid program: expected executable on PATH".into()),
            "restore.allow_list" => {
                json!(serde_json::from_str::<Vec<String>>(text).map_err(|e| e.to_string())?)
            }
            _ => return Err("terminal / all".into()),
        };
        self.update_local(key, value)
    }
    fn update_local(&mut self, key: &str, value: serde_json::Value) -> Result<(), String> {
        let prefs = self.preferences.as_mut().ok_or("missing settings")?;
        prefs.set_local(&key.split('.').collect::<Vec<_>>(), value)?;
        let mut extra: Extra = serde_json::from_value(
            serde_json::to_value(prefs.effective()).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        extra.launch_filter = prefs.launch_filter().into();
        self.persist_preferences()?;
        if key == "theme" {
            self.settings.as_mut().unwrap().draft.theme = match extra.theme.as_str() {
                "light" => settings::Appearance::Light,
                "dark" => settings::Appearance::Dark,
                _ => settings::Appearance::System,
            };
        }
        extra.kinds = std::mem::take(&mut self.config.extra.kinds);
        self.config.extra = extra;
        Ok(())
    }
    pub(in crate::output::views) fn option_page(
        &mut self,
        d: Display,
        code: Option<K>,
        b: &mut Buffer,
        out: &mut Pending,
    ) {
        let mut entries: Vec<_> = catalog::entries().collect();
        entries.extend([
            ("status-format[1]", ""),
            ("status-format[2]", ""),
            ("status-format[3]", ""),
            ("status-format[4]", ""),
        ]);
        entries.extend(
            LOCAL
                .into_iter()
                .zip(["false", "true", "terminal", "system", "", "[]"]),
        );
        let e = &mut self.config.options;
        let extra = &self.config.extra;
        for (k, v) in LOCAL.into_iter().zip([
            extra.direct_keys.to_string(),
            extra.tmux_shim.to_string(),
            if extra.launch_filter == "all" {
                "all"
            } else {
                "terminal"
            }
            .into(),
            extra.theme.clone(),
            extra.restore.program.clone().unwrap_or_default(),
            serde_json::json!(extra.restore.allow_list).to_string(),
        ]) {
            e.values.insert(k.into(), v);
        }
        let mut code = code;
        if e.edit.is_none() {
            match code {
                Some(K::Esc) if e.filtering || !e.filter.is_empty() => {
                    e.filter.clear();
                    e.filtering = false;
                    e.index = 0;
                    code = None;
                }
                Some(K::Char('/')) if !e.filtering => {
                    e.filtering = true;
                    e.filter.clear();
                    e.index = 0;
                    code = None;
                }
                Some(K::Char(c)) if e.filtering && !c.is_control() => {
                    e.filter.push(c);
                    e.index = 0;
                    code = None;
                }
                Some(K::Backspace) if e.filtering => {
                    e.filter.pop();
                    e.index = 0;
                    code = None;
                }
                Some(K::Enter | K::Down | K::Up | K::Delete) => e.filtering = false,
                _ => (),
            }
        }
        let query = e.filter.to_lowercase();
        entries.retain(|(k, _)| {
            if LOCAL.contains(k) {
                matches!(query.as_str(), "-s" | "server" | "сервер") || label(k).contains(&query)
            } else {
                catalog::matches(k, &query, d.lang)
            }
        });
        e.index = e.index.min(entries.len().saturating_sub(1));
        if let Some(&(key, default)) = entries.get(e.index) {
            match (code, e.edit.as_mut()) {
                (Some(K::Esc), Some(_)) => e.edit = None,
                (Some(K::Esc), None) => {
                    self.page = "settings";
                    return;
                }
                (Some(K::Char(c)), Some(v)) if !c.is_control() => v.push(c),
                (Some(K::Backspace), Some(v)) => {
                    v.pop();
                }
                (Some(K::Enter), Some(v)) => {
                    let value = v.clone();
                    if LOCAL.contains(&key) {
                        match self.save_extra(key, &value) {
                            Ok(()) => {
                                self.config.options.edit = None;
                                self.config.options.error.clear()
                            }
                            Err(msg) => self.config.options.error = msg,
                        }
                        return;
                    }
                    let flag = match catalog::scope(key) {
                        "-w" => "-gw",
                        "-p" => "-gp",
                        flag => flag,
                    };
                    let script =
                        format!("set-option {flag} {key} '{}'", value.replace('\'', "'\\''"));
                    if !vibe_mux::bus::parser::parse(&script).is_ok_and(|inv| {
                        inv.commands.len() == 1 && inv.commands[0].args == [key, &value]
                    }) {
                        e.error = "Invalid value".into()
                    } else {
                        out.script = Some(script);
                        e.edit = None;
                    }
                }
                (Some(K::Enter), None) => {
                    e.edit = Some(e.values.get(key).cloned().unwrap_or_else(|| default.into()))
                }
                (Some(K::Delete), None) if LOCAL.contains(&key) => {
                    self.config.options.error = self
                        .update_local(key, serde_json::Value::Null)
                        .err()
                        .unwrap_or_default();
                    return;
                }
                (Some(K::Delete), None) => {
                    out.script = Some(match catalog::scope(key) {
                        "-w" => format!("set-option -wu {key}; set-option -gwu {key}"),
                        "-p" => format!("set-option -pu {key}; set-option -gpu {key}"),
                        flag => format!("set-option {flag}u {key}"),
                    })
                }
                (Some(K::Down), None) => e.index = (e.index + 1) % entries.len(),
                (Some(K::Up), None) => e.index = (e.index + entries.len() - 1) % entries.len(),
                _ => (),
            }
        }
        b.reset();
        if d.height < 3 || d.width == 0 {
            return;
        }
        let t = vibe_tui_kit::UiTokens::for_tier(d.tier);
        b.set_stringn(
            0,
            0,
            format!(
                "{}  /{}",
                d.lang.tr("All tmux options", "Все параметры tmux"),
                e.filter
            ),
            d.width as usize,
            t.ribbon,
        );
        let conf = vibe_mux::model::options::config_path()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .unwrap_or_default();
        let count = d.height as usize - 2;
        for (i, (k, default)) in entries
            .iter()
            .enumerate()
            .skip(e.index / count * count)
            .take(count)
        {
            let sel = i == e.index;
            let value = e.values.get(*k).map_or(*default, String::as_str);
            let v = if sel {
                e.edit.as_deref().unwrap_or(value)
            } else {
                value
            };
            let (badge, origin) = if LOCAL.contains(k) {
                let name = if *k == "launch.show" {
                    "agents.launch.show".into()
                } else {
                    label(k)
                };
                (
                    "-s",
                    self.preferences.as_ref().and_then(|prefs| {
                        prefs.setting_origin(
                            &name,
                            &self.config.source,
                            self.config.path.as_deref(),
                        )
                    }),
                )
            } else {
                let canonical = catalog::scope(k);
                let badge = e
                    .origins
                    .get(*k)
                    .map(|(flag, _)| flag.as_str())
                    .filter(|flag| *flag != "-g" && !(canonical == "-p" && *flag == "-w"))
                    .unwrap_or(canonical);
                let source = match e.origin(k, default) {
                    Some("runtime") | None if !e.origins.contains_key(*k) => {
                        source(&conf, k, value).or_else(|| e.origin(k, default).map(String::from))
                    }
                    other => other.map(String::from),
                };
                (badge, source)
            };
            let origin = match origin.as_deref() {
                Some("runtime") => d.lang.tr("runtime", "во время работы"),
                Some(source) => source,
                None => d.lang.tr("default", "по умолчанию"),
            };
            b.set_stringn(
                0,
                (i % count + 1) as u16,
                format!(
                    "{} {:28} {v:16} {origin} · {} {default:?}",
                    badge,
                    label(k),
                    d.lang.tr("default:", "по умолчанию:")
                ),
                d.width as usize,
                if sel { t.key_tip } else { t.ribbon },
            );
        }
        let hint = if !e.error.is_empty() {
            &e.error
        } else if e.edit.is_some() {
            d.lang.tr(
                "Enter — save · Esc — cancel",
                "Enter — сохранить · Esc — отменить",
            )
        } else {
            d.lang.tr(
                "↑↓ · / filter · Enter — edit · Del — reset · Esc — back",
                "↑↓ · / фильтр · Enter — изменить · Del — сбросить · Esc — назад",
            )
        };
        b.set_stringn(0, d.height - 1, hint, d.width as usize, t.ribbon);
    }
}

fn label(key: &str) -> String {
    if LOCAL.contains(&key) && key != "launch.show" {
        format!("vibemux.{key}")
    } else {
        key.into()
    }
}
fn source(conf: &str, key: &str, value: &str) -> Option<String> {
    let mut origin = None;
    for (i, line) in conf.lines().enumerate() {
        let Ok(inv) = vibe_mux::bus::parser::parse(line) else {
            continue;
        };
        let [cmd] = inv.commands.as_slice() else {
            continue;
        };
        if cmd.spec.name == "set-option" && cmd.args.first().is_some_and(|k| k == key) {
            if cmd.has('u') {
                origin = None;
            } else if cmd.args.get(1).is_some_and(|v| v == value) {
                origin = Some(format!("vibemux.conf:{}", i + 1));
            }
        }
    }
    origin
}

#[cfg(test)]
mod live {
    use super::*;
    use std::sync::{Arc, Mutex};
    use vibe_mux::server::{Client, ClientHost, ClientHostFactory, Effects, Server, Surfaces};

    #[derive(Clone, Default)]
    struct Capture(Arc<Mutex<Option<Arc<ModelSnapshot>>>>);
    impl ClientHostFactory for Capture {
        fn create(&mut self, _: ClientId) -> Box<dyn ClientHost> {
            Box::new(self.clone())
        }
    }
    impl ClientHost for Capture {
        fn render(&mut self, model: Arc<ModelSnapshot>, _: Surfaces) -> Effects {
            *self.0.lock().unwrap() = Some(model);
            Default::default()
        }
    }
    fn display() -> Display {
        Display {
            width: 120,
            height: 64,
            lang: UiLang::En,
            tier: vibe_tui_kit::UiTier::T3,
        }
    }
    fn script(key: &str, value: Option<&str>) -> String {
        let d = display();
        let mut v = Views::default();
        v.load_path(d, None);
        let mut b = Buffer::empty(Rect::new(0, 0, d.width, d.height));
        let mut out = Pending::default();
        let mut press = |code| v.option_page(d, Some(code), &mut b, &mut out);
        for c in format!("/{key}").chars() {
            press(K::Char(c));
        }
        if let Some(value) = value {
            press(K::Enter);
            for _ in 0..16 {
                press(K::Backspace);
            }
            for c in value.chars() {
                press(K::Char(c));
            }
            press(K::Enter);
        } else {
            press(K::Delete);
        }
        out.script.unwrap()
    }
    #[test]
    fn server_filter_includes_local_rows() {
        let d = display();
        for query in ["-s", "server", "сервер"] {
            let mut v = Views::default();
            v.load_path(d, None);
            let mut b = Buffer::empty(Rect::new(0, 0, d.width, d.height));
            for c in format!("/{query}").chars() {
                v.option_page(d, Some(K::Char(c)), &mut b, &mut Pending::default());
            }
            let text: String = b.content.iter().map(|c| c.symbol()).collect();
            for key in LOCAL {
                assert!(
                    text.contains(&format!("-s {}", label(key))),
                    "{query}: {key}"
                );
            }
        }
    }
    #[test]
    fn editor_updates_live_session_and_survives_restart_and_reset() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("vibemux.conf");
        let cases = [
            ("mode-keys", "vi", "emacs", "-w"),
            ("switch-mode-match-style", "bold", "reverse", "-w"),
            ("pane-border-status", "bottom", "off", "-w"),
            ("allow-passthrough", "all", "off", "-p"),
        ];
        for stage in 0..3 {
            let capture = Capture::default();
            let server = Server::start_with_config(
                &tmp.path().join(format!("ipc{stage}")),
                vec![],
                Box::new(capture.clone()),
                Some(path.clone()),
            )
            .unwrap();
            let mut ctl = Client::connect(&server.endpoint).unwrap();
            ctl.execute("new-session -s desk").unwrap();
            let (mut client, _) = Client::attach(
                &server.endpoint,
                SessionId(0),
                ClientCapabilities {
                    size: TermSize::cells(120, 36),
                    read_only: false,
                    ignore_size: false,
                    tier_t3: true,
                    is_ui_client: true,
                    label: String::new(),
                },
            )
            .unwrap();
            let check = |client: &mut Client, key: &str, expected: &str| {
                client.input(b"\x02r").unwrap();
                let model = capture.0.lock().unwrap().clone();
                let session = model.as_ref().unwrap().sessions.values().next().unwrap();
                assert_eq!(session.options.value(key), expected, "{stage}: {key}");
                assert_eq!(
                    client
                        .execute(&format!("show-options -v {key}"))
                        .unwrap()
                        .trim(),
                    expected
                );
            };
            if stage == 0 {
                client.execute(&script("buffer-limit", Some("77"))).unwrap();
                assert!(
                    ctl.execute("show-options -Hs")
                        .unwrap()
                        .contains("-s\tdefault\tbuffer-limit 77\n")
                );
                assert!(client.execute("show-options -g buffer-limit").is_err());
                client.execute(&script("buffer-limit", None)).unwrap();
                assert!(
                    !ctl.execute("show-options -Hs")
                        .unwrap()
                        .contains("buffer-limit ")
                );
            }
            for (key, value, default, scope) in cases {
                if stage == 0 {
                    client.execute(&script(key, Some(value))).unwrap();
                }
                let reset = if key == "pane-border-status" {
                    "top"
                } else {
                    default
                };
                check(&mut client, key, if stage == 2 { reset } else { value });
                if stage == 1 {
                    client
                        .execute(&format!(
                            "set-option -g {key} {value}; set-option {scope} {key} {value}"
                        ))
                        .unwrap();
                    client.execute(&script(key, None)).unwrap();
                    check(&mut client, key, reset);
                    assert_eq!(
                        client
                            .execute(&format!("show-options -gv {key}"))
                            .unwrap()
                            .trim(),
                        default
                    );
                }
            }
        }
    }
}

#[test]
fn localized_live_filter_and_scoped_reset() {
    for (lang, query, key, flag) in [
        (UiLang::Ru, "СКВОЗНАЯ", "allow-passthrough", "-p"),
        (UiLang::En, "buffer-limit", "buffer-limit", "-s"),
        (UiLang::En, "pane-base-index", "pane-base-index", "-w"),
        (UiLang::Ru, "клавиша входа", "prefix", "-g"),
    ] {
        let mut v = Views::default();
        let d = Display {
            lang,
            width: 120,
            height: 22,
            tier: vibe_tui_kit::UiTier::T3,
        };
        v.load_path(d, None);
        let mut b = Buffer::empty(Rect::new(0, 0, d.width, d.height));
        let mut out = Pending::default();
        for c in format!("/{query}").chars() {
            v.option_page(d, Some(K::Char(c)), &mut b, &mut out);
        }
        let row = (0..d.width).map(|x| b[(x, 1)].symbol()).collect::<String>();
        assert!(row.starts_with(&format!("{flag} {key}")), "{row}");
        v.option_page(d, Some(K::Delete), &mut b, &mut out);
        let mut expected = format!("set-option {flag}u {key}");
        if matches!(flag, "-p" | "-w") {
            expected.push_str(&format!("; set-option -g{}u {key}", &flag[1..]));
        }
        assert_eq!(out.script, Some(expected));
    }
}
