#![deny(unsafe_code)]
use super::*;
#[path = "launchers.rs"]
mod launchers;
#[path = "local.rs"]
mod local;
use local::LOCAL;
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
    pub(in crate::output::views) fn value(&self, key: &str) -> Option<&str> {
        self.values.get(key).map(String::as_str)
    }
    pub(in crate::output::views) fn origin(&self, key: &str, default: &str) -> Option<&str> {
        if let Some((_, source)) = self.origins.get(key) {
            return (source != "default").then_some(source);
        }
        self.values
            .get(key)
            .filter(|v| v.as_str() != default)
            .map(|_| "runtime")
    }
    // Older relays do not return an option table for the annotated request.
    pub(super) fn seed(&mut self, opts: &vibe_mux::model::OptionStore) {
        for (k, _) in vibe_mux::model::options::catalog() {
            self.values
                .entry(k.into())
                .or_insert_with(|| opts.value(k).into());
        }
    }
    pub(in crate::output::views) fn inspect(&mut self, key: &str) {
        self.filter = key.into();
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
        if let Some(field) = key.strip_prefix("launcher.") {
            return self.save_launchers(field, text);
        }
        use serde_json::json;
        let value = match key {
            "mouse" | "broadcast" | "slim" | "reduced_motion" | "direct_keys" | "tmux_shim" => {
                json!(text.parse::<bool>().map_err(|_| "true / false")?)
            }
            "theme" if matches!(text, "system" | "dark" | "light") => json!(text),
            "theme" => return Err("Invalid vibemux.theme: expected system, dark or light".into()),
            "launch.show" if matches!(text, "terminal" | "all") => json!(text),
            "restore.program" if text.is_empty() || vibe_settings::vibemux::executable(text) => {
                json!(text)
            }
            "restore.program" => return Err("Invalid program: expected executable on PATH".into()),
            "leader" | "ribbon_mode" | "dock_visibility" => json!(text),
            "grids" => json!(
                serde_json::from_str::<BTreeMap<String, vibe_settings::vibemux::Grid>>(text)
                    .map_err(|e| e.to_string())?
            ),
            "trusted_repos" | "restore.allow_list" => {
                json!(serde_json::from_str::<Vec<String>>(text).map_err(|e| e.to_string())?)
            }
            _ => return Err("terminal / all".into()),
        };
        self.update_local(key, value)
    }
    fn update_local(&mut self, key: &str, value: serde_json::Value) -> Result<(), String> {
        if let Some(field) = key.strip_prefix("launcher.") {
            return self.save_launchers(field, &LOCAL[&format!("vibemux.{key}")]);
        }
        let mut prefs = self.preferences.clone().ok_or("missing settings")?;
        let mouse = value.as_bool();
        if key == "mouse" {
            prefs.refresh_repository()?;
            if prefs.save_repository_mouse(mouse)? {
                self.preferences = Some(prefs);
                self.sync_preview(key);
                // The server reloads shared preferences before each request. A second
                // unset after removing L3 could delete a newly exposed L1 value.
                self.config.pending_mouse = Some("show-options -H");
                return Ok(());
            }
        }
        prefs.set_local(&key.split('.').collect::<Vec<_>>(), value)?;
        let mut extra: Extra = serde_json::from_value(
            serde_json::to_value(prefs.effective()).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        extra.launch_filter = prefs.launch_filter().into();
        let old = self.preferences.replace(prefs);
        if let Err(err) = self.persist_preferences() {
            self.preferences = old;
            return Err(err);
        }
        self.sync_preview(key);
        if key == "mouse" {
            self.config.queue_mouse(mouse);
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
        let mut current = self
            .preferences
            .as_ref()
            .map(local::values)
            .unwrap_or_default();
        let e = &mut self.config.options;
        let launcher_origins = launchers::read(self.config.path.as_deref(), &mut current)
            .unwrap_or_else(|err| {
                e.error = err;
                BTreeMap::new()
            });
        for (k, default) in LOCAL.iter() {
            entries.push((k.as_str(), default.as_str()));
            e.values
                .insert(k.clone(), current.get(k).unwrap_or(default).clone());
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
            if LOCAL.contains_key(*k) {
                matches!(query.as_str(), "-s" | "server" | "сервер") || k.contains(&query)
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
                    if LOCAL.contains_key(key) {
                        match self.save_extra(relative(key), &value) {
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
                (Some(K::Delete), None) if LOCAL.contains_key(key) => {
                    self.config.options.error = self
                        .update_local(relative(key), serde_json::Value::Null)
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
            let (badge, origin) = if k.starts_with("vibemux.launcher.") {
                ("-s", launcher_origins.get(*k).cloned())
            } else if LOCAL.contains_key(*k) {
                let name = *k;
                (
                    "-s",
                    self.preferences.as_ref().and_then(|prefs| {
                        prefs.setting_origin(name, &self.config.source, self.config.path.as_deref())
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
            let prefix = format!("{badge} {k:28} {v:16} ");
            // Keep the filename and line visible when the full path won't fit.
            use unicode_width::UnicodeWidthStr;
            let compact;
            let origin = if prefix.width() + origin.width() > usize::from(d.width)
                && let Some((_, file)) = origin.rsplit_once(['/', '\\'])
            {
                compact = format!("…/{file}");
                &compact
            } else {
                origin
            };
            b.set_stringn(
                0,
                (i % count + 1) as u16,
                format!(
                    "{prefix}{origin} · {} {default:?}",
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

fn relative(key: &str) -> &str {
    key.split_once('.').unwrap().1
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
#[path = "live.rs"]
mod tests;
