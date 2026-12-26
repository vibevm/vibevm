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
            let value = if item.id == HandOver {
                if value == "latest" { "on" } else { "off" }
            } else {
                value
            };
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
            "options" => self.option_page(d, code, b, out),
            "command" if code != Some(K::Esc) => {
                self.command_prompt(d, code, b);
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
fn config_category_follows_real_prefix_assignments() {
    for lang in [UiLang::En, UiLang::Ru] {
        let d = Display {
            lang,
            width: 120,
            height: 36,
            tier: vibe_tui_kit::UiTier::T3,
        };
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("vibemux.conf");
        let mut v = Views::default();
        v.load_path(d, None);
        v.open(Some("settings"));
        let mut b = Buffer::empty(Rect::new(0, 0, d.width, d.height));
        for key in std::iter::once(K::Tab).chain(std::iter::repeat_n(K::Down, 9)) {
            v.settings_page(d, Some(KeyEvent::from(key)), &mut b);
        }
        let text = |b: &Buffer| b.content.iter().map(|c| c.symbol()).collect::<String>();
        for expected in [
            lang.tr("default", "по умолчанию"),
            lang.tr("does not set it", "не задаёт"),
            "~/.config/vibemux/vibemux.conf",
        ] {
            assert!(text(&b).contains(expected), "{}", text(&b));
        }
        use vibe_mux::server::{Client, ClientHost, ClientHostFactory, Server};
        struct Host;
        impl ClientHostFactory for Host {
            fn create(&mut self, _: ClientId) -> Box<dyn ClientHost> {
                unreachable!()
            }
        }
        let server = Server::start_with_config(
            &tmp.path().join("ipc"),
            vec![],
            Box::new(Host),
            Some(path.clone()),
        )
        .unwrap();
        let mut ctl = Client::connect(&server.endpoint).unwrap();
        ctl.execute("set-option -s buffer-limit 75; set-option -g prefix F12")
            .unwrap();
        v.config.conf = Some(path);
        v.settings_page(d, None, &mut b);
        assert!(text(&b).contains("vibemux.conf:2"), "{}", text(&b));
    }
}
