#![deny(unsafe_code)]
use super::*;

pub(super) fn default_value(key: &str) -> &'static str {
    vibe_mux::model::options::catalog()
        .find(|(k, _)| *k == key)
        .map_or("C-b", |(_, v)| v)
}
impl Config {
    pub(super) fn populate(&self, page: &mut settings::Settings) {
        for item in settings::SETTINGS.iter().filter(|d| d.id.control()) {
            if item.scope == "client" {
                continue;
            }
            let key = item.tmux_option.unwrap_or(item.key);
            let value = self
                .options
                .value(key)
                .unwrap_or_else(|| default_value(key));
            page.controls.values.insert(item.key, value.into());
        }
    }
    pub(super) fn prefix(&self, page: &mut settings::Settings) -> Option<String> {
        let canonical = "~/.config/vibemux/vibemux.conf";
        let home = env::var_os("HOME")
            .or_else(|| env::var_os("USERPROFILE"))
            .map(PathBuf::from);
        let label = self
            .conf
            .as_ref()
            .map(|p| {
                if home.as_ref().is_some_and(|h| h.join(&canonical[2..]) == *p) {
                    canonical.into()
                } else {
                    p.display().to_string()
                }
            })
            .unwrap_or_else(|| canonical.into());
        page.controls.config = label.clone();
        let text = self
            .conf
            .as_ref()
            .and_then(|path| fs::read_to_string(path).ok())
            .unwrap_or_default();
        let mut origin = None;
        for (i, line) in text.lines().enumerate() {
            let Ok(inv) = vibe_mux::bus::parser::parse(line) else {
                continue;
            };
            for cmd in inv.commands {
                if cmd.spec.name == "set-option"
                    && cmd.value('t').is_none()
                    && cmd.args.first().is_some_and(|name| name == "prefix")
                {
                    origin = (!cmd.has('u') && cmd.args.len() == 2)
                        .then(|| format!("{label}:{}", i + 1));
                }
            }
        }
        Some(origin.unwrap_or_else(|| "default".into()))
    }
}

impl Views {
    pub(in crate::output::views) fn settings_surface(
        &mut self,
        d: Display,
        key: Option<KeyEvent>,
        code: Option<K>,
        b: &mut Buffer,
        out: &mut Pending,
    ) -> bool {
        match self.page {
            "confirm-close" => {
                if matches!(code, Some(K::Enter | K::Esc)) {
                    let script = self.config.close_request.take();
                    if code == Some(K::Enter) {
                        out.script = script;
                        self.config.confirmed = out.script.is_some();
                    }
                    self.close();
                }
            }
            "options" => self.option_page(d, code, b, out),
            "command" if code != Some(K::Esc) => {
                self.command_prompt(d, code, b, out);
                if self.page == "settings" {
                    self.settings_page(d, None, b);
                    self.config.requested_origins = true;
                    out.script = Some("show-options -H".into());
                    out.refresh = true;
                }
            }
            "settings" | "quick" => {
                if code == Some(K::Esc)
                    && !self.settings.as_ref().is_some_and(|s| {
                        s.confirm_reset.is_some()
                            || s.filter.is_some()
                            || s.controls.editing.is_some()
                    })
                {
                    return false;
                }
                self.settings_page(d, key, b);
                if let Some(script) = self.settings.as_mut().unwrap().controls.script.take() {
                    out.script = Some(script);
                }
                if self.page == "options"
                    || (self.page == "settings"
                        && !self.config.requested_origins
                        && out.script.is_none())
                {
                    self.config.requested_origins = true;
                    out.script = Some("show-options -H".into());
                }
            }
            _ => return false,
        }
        true
    }
}

#[test]
fn clipboard_category_edits_server_policy_and_resets_origin() {
    use vibe_mux::server::{Client, Server};
    for lang in [UiLang::En, UiLang::Ru] {
        let tmp = tempfile::tempdir().unwrap();
        let server =
            Server::start_with_config(&tmp.path().join("ipc"), vec![], Box::new(tests::Host), None)
                .unwrap();
        let mut ctl = Client::connect(&server.endpoint).unwrap();
        ctl.execute("new-session -s desk").unwrap();
        let d = Display {
            lang,
            width: 140,
            height: 36,
            tier: vibe_tui_kit::UiTier::T3,
        };
        let mut v = Views::default();
        v.load_path(d, None);
        v.open(Some("settings"));
        let mut b = Buffer::empty(Rect::new(0, 0, d.width, d.height));
        let mut press = |code: Option<K>| {
            let mut out = Pending::default();
            v.config
                .options
                .load(&ctl.execute("show-options -Hs").unwrap());
            assert!(v.settings_surface(d, code.map(KeyEvent::from), code, &mut b, &mut out));
            if let Some(script) = &out.script {
                ctl.execute(script).unwrap();
            }
            (
                out.script,
                b.content.iter().map(|c| c.symbol()).collect::<String>(),
                ctl.execute("show-options -sv set-clipboard").unwrap(),
                ctl.execute("show-options -Hs").unwrap(),
            )
        };
        for k in [K::Tab, K::Down, K::Down, K::Down, K::Down, K::Right] {
            press(Some(k));
        }
        for (value, script) in [
            ("off", "set-option -s set-clipboard off"),
            ("on", "set-option -s set-clipboard on"),
            ("external", "set-option -su set-clipboard"),
        ] {
            let reset = value == "external";
            if reset {
                press(Some(K::Delete));
                press(Some(K::Tab));
            }
            let (sent, _, actual, rows) = press(Some(K::Enter));
            assert_eq!(sent.as_deref(), Some(script));
            assert_eq!(actual.trim(), value);
            let origin = if reset { "default" } else { "runtime" };
            assert!(
                rows.contains(&format!("-s\t{origin}\tset-clipboard {value}")),
                "{rows}"
            );
            let text = press(None).1;
            let label = if reset {
                lang.tr("default", "по умолчанию")
            } else {
                lang.tr("runtime", "во время работы")
            };
            assert!(
                text.contains(&format!("tmux: set-clipboard -s · {label}"))
                    && text.contains(Clipboard.descriptor().label(lang)),
                "{text}"
            );
        }
    }
}

#[test]
fn config_category_follows_real_prefix_assignments() {
    if !tests::isolated_settings() {
        return;
    }
    let repo = env::current_dir().unwrap();
    let (_server, mut ctl) = tests::restarted_prefix(&repo);
    for configured in [true, false] {
        if !configured {
            ctl.execute("set-option -gu prefix").unwrap();
        }
        let rows = ctl.execute("show-options -H").unwrap();
        if !configured {
            assert!(rows.contains("\tdefault\tprefix C-b"), "{rows}");
        }
        for lang in [UiLang::En, UiLang::Ru] {
            let d = Display {
                lang,
                width: 240,
                height: 36,
                tier: vibe_tui_kit::UiTier::T3,
            };
            let mut v = Views::default();
            v.load_config(d);
            v.config.options.load(&rows);
            v.open(Some("settings"));
            let mut b = Buffer::empty(Rect::new(0, 0, d.width, d.height));
            for key in std::iter::once(K::Tab).chain(std::iter::repeat_n(K::Down, 9)) {
                v.settings_page(d, Some(KeyEvent::from(key)), &mut b);
            }
            let text: String = b.content.iter().map(|c| c.symbol()).collect();
            assert!(
                text.contains(repo.join("vibemux.conf").to_str().unwrap()),
                "{text}"
            );
            if configured {
                assert!(text.contains("vibemux.conf:2"), "{text}");
            } else {
                assert!(
                    text.contains(lang.tr("default · does not set it", "по умолчанию · не задаёт")),
                    "{text}"
                );
            }
        }
    }
}
