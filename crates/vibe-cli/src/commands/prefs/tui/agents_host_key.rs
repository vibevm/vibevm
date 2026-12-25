#![deny(unsafe_code)]
use super::{agents_pages_state::Host, state::PrefsApp};
use anyhow::{Result, ensure};
use base64::{
    Engine as _,
    engine::general_purpose::{STANDARD, STANDARD_NO_PAD},
};
use ratatui_crossterm::crossterm::event::KeyCode as K;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Write},
    path::Path,
};

#[derive(PartialEq)]
pub(super) struct Contact {
    name: &'static str,
    address: &'static str,
    blob: &'static str,
    fingerprint: String,
}
impl Contact {
    pub(super) fn new(host: &Host) -> Option<Self> {
        let blob = host.public_key?;
        let bytes = STANDARD.decode(blob).ok()?;
        if host.trusted
            || host.key != "ED25519"
            || bytes.len() != 51
            || !bytes.starts_with(b"\0\0\0\x0bssh-ed25519\0\0\0\x20")
        {
            return None;
        }
        Some(Self {
            name: host.name,
            address: host.address,
            blob,
            fingerprint: format!("SHA256:{}", STANDARD_NO_PAD.encode(Sha256::digest(bytes))),
        })
    }
    fn save(&self, dir: &Path) -> Result<()> {
        ensure!(
            !self.name.is_empty()
                && self
                    .name
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c)),
            "invalid host"
        );
        ensure!(
            dir.is_absolute()
                && !dir
                    .iter()
                    .any(|part| part.eq_ignore_ascii_case(std::ffi::OsStr::new(".ssh"))),
            "invalid state directory"
        );
        let path = dir.join("known_hosts");
        let lock_path = dir.join("known_hosts.lock");
        for p in [&path, &lock_path] {
            vibe_settings::persist::patch::check(p)?;
        }
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.recursive(true).create(dir)?;
        vibe_settings::persist::patch::check(&lock_path)?;
        // Lock a stable sibling: replacement changes the inode of the store itself.
        let mut options = fs::OpenOptions::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let lock = options
            .create(true)
            .truncate(false)
            .write(true)
            .open(lock_path)?;
        lock.lock()?;
        let mut raw = match fs::read_to_string(&path) {
            Ok(s) => s,
            Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(e.into()),
        };
        let entry = format!("{} ssh-ed25519 {}", self.name, self.blob);
        let mut present = false;
        for line in raw.lines() {
            if line
                .split_whitespace()
                .next()
                .is_some_and(|s| s.eq_ignore_ascii_case(self.name))
            {
                ensure!(line == entry, "host key changed");
                present = true;
            }
        }
        if present {
            return Ok(());
        }
        if !raw.is_empty() && !raw.ends_with('\n') {
            raw.push('\n');
        }
        let mut temp = tempfile::NamedTempFile::new_in(dir)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            temp.as_file()
                .set_permissions(fs::Permissions::from_mode(0o600))?;
        }
        writeln!(temp, "{raw}{entry}")?;
        temp.as_file().sync_all()?;
        temp.persist(path)?;
        Ok(())
    }
    pub(super) fn lines(&self, app: &PrefsApp) -> Vec<String> {
        let l = app.lang;
        vec![
            format!(
                "{} {} · {}",
                l.tr("New host", "Новый хост"),
                self.name,
                l.tr("ED25519 key", "ключ ED25519")
            ),
            self.address.into(),
            self.fingerprint.clone(),
            l.tr(
                "1 Trust · 3 Cancel · C Copy",
                "1 Доверять · 3 Отмена · С Копировать",
            )
            .into(),
            l.tr(
                "vibevm store only · Enter cancels",
                "Только в vibevm · Ввод — отмена",
            )
            .into(),
            app.flash.clone().unwrap_or_default(),
        ]
    }
}

pub(super) fn handle(app: &mut PrefsApp, code: K, copy: impl FnOnce(&str) -> bool) {
    let l = app.lang;
    let a = &mut app.agents;
    let Some(contact) = &a.host_confirm else {
        return;
    };
    match code {
        K::Char('c' | 'C' | 'с' | 'С') => {
            app.flash = Some(
                if copy(&contact.fingerprint) {
                    l.tr("Fingerprint copied", "Отпечаток скопирован")
                } else {
                    l.tr("Copy failed", "Не удалось скопировать")
                }
                .into(),
            );
            return;
        }
        K::Char('1') => {
            let Some(host) = a.hosts.get_mut(a.host_index) else {
                return;
            };
            if Contact::new(host).as_ref() != Some(contact) {
                a.host_confirm = None;
                return;
            }
            #[cfg(test)]
            let dir = a
                .test_state
                .clone()
                .ok_or_else(|| anyhow::anyhow!("missing test state"));
            #[cfg(not(test))]
            let dir = crate::commands::agents::state_dir();
            if dir.and_then(|path| contact.save(&path)).is_err() {
                app.flash = Some(l.tr("Key not saved", "Ключ не сохранён").into());
                return;
            }
            host.trusted = true;
        }
        K::Esc | K::Enter | K::Char('3') => {}
        _ => return,
    }
    a.host_confirm = None;
    app.flash = None;
}

#[test]
fn concurrent_contacts_merge() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path().join("state");
    std::thread::scope(|scope| {
        for name in ["build-1", "host-b"] {
            let path = &dir;
            scope.spawn(move || {
                Contact {
                    name,
                    address: name,
                    blob: super::vis1a_ext_settings_frames::KEY,
                    fingerprint: String::new(),
                }
                .save(path)
                .unwrap()
            });
        }
    });
    let path = dir.join("known_hosts");
    let data = fs::read_to_string(&path)?;
    assert_eq!(data.lines().count(), 2);
    for name in ["build-1", "host-b"] {
        assert!(data.contains(&format!("{name} ssh-ed25519 ")));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(dir.metadata()?.permissions().mode() & 0o777, 0o700);
        assert_eq!(path.metadata()?.permissions().mode() & 0o777, 0o600);
    }
    Ok(())
}

pub(super) fn draw(
    app: &PrefsApp,
    contact: &Contact,
    b: &mut ratatui_core::buffer::Buffer,
    r: ratatui_core::layout::Rect,
) {
    use crate::commands::tree::tui::theme::Role;
    use ratatui_core::text::Line;
    let width = usize::from(r.width.saturating_sub(2).max(1));
    let mut rows = Vec::new();
    for line in contact.lines(app) {
        for chunk in line.chars().collect::<Vec<_>>().chunks(width) {
            rows.push(chunk.iter().collect::<String>());
        }
    }
    let start = r.height.saturating_sub(rows.len() as u16);
    for (i, line) in rows.into_iter().enumerate() {
        let y = start + i as u16;
        if y >= r.height {
            break;
        }
        for x in r.x..r.right() {
            b[(x, r.y + y)].reset();
        }
        super::agents_render::show(
            b,
            r,
            y,
            Line::styled(format!("  {line}"), app.theme.role_fg_bold(Role::Iris)),
            &app.theme,
        );
    }
}
