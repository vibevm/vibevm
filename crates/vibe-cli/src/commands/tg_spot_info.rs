//! Status and onboarding cards. Project public fields, never serialize a config or peer.
use super::*;
use vibe_core::spot::SpotRegistryConfig;
use vibe_registry::spot::{
    peers::CachedHead,
    progress::{peer_display_name, safe_label},
    transport::PeerInfo,
};

fn mode(s: &SpotRegistryConfig) -> &'static str {
    if s.carrier.is_some() {
        "raw"
    } else if s.key_ref.is_some() {
        "encrypted"
    } else {
        "plain"
    }
}
fn mode_label(s: &SpotRegistryConfig) -> String {
    match mode(s) {
        "raw" => tr("raw archives", "архивы (raw)"),
        "encrypted" => tr("encrypted PNG", "шифрованный PNG"),
        _ => tr("plain PNG", "открытый PNG"),
    }
    .into()
}
fn section(reg: &RegistrySection) -> Result<&SpotRegistryConfig> {
    reg.spot
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("missing Spot configuration"))
}
fn public_url(url: &str) -> Option<String> {
    let handle = url.strip_prefix("https://t.me/")?.trim_end_matches('/');
    let first = handle.as_bytes().first()?;
    (first.is_ascii_alphabetic()
        && handle.len() <= 32
        && handle
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_')
        && !matches!(handle, "joinchat" | "c" | "s"))
    .then(|| format!("https://t.me/{handle}"))
}
pub(super) fn link(ctx: &output::Context, path: &Path, name: &str) -> Result<()> {
    let reg = load_spot_registry_section(path, name)?;
    let s = section(&reg)?;
    let public = s.registry.url.as_deref().and_then(public_url);
    // Never interpolate shell syntax or options from a local alias into a copyable command.
    let alias = if name.starts_with('-')
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    {
        "<name>"
    } else {
        name
    };
    let cmd = if mode(s) == "encrypted" {
        format!("vibe registry spot export-access {alias} access.zip --zip")
    } else {
        format!(
            "vibe registry spot add {alias} {}{}",
            public.as_deref().unwrap_or("<invite_link>"),
            if s.carrier.is_some() { " --raw" } else { "" }
        )
    };
    let repo = safe_label(name);
    if ctx.is_json() {
        return ctx.emit_json(&serde_json::json!({"repo":repo,"repo_id":s.repo_id.as_deref().map(safe_label),"mode":mode(s),"public_url":public,"share_command":cmd}));
    }
    ui::done(
        ctx,
        tr("Repository access", "Подключение к репозиторию"),
        &[
            (tr("Repository", "Репозиторий"), repo),
            (tr("Mode", "Режим"), mode_label(s)),
            (
                tr("Public link", "Ссылка"),
                public.unwrap_or_else(|| {
                    tr(
                        "private chat (invite not printed)",
                        "закрытый чат (инвайт не выводится)",
                    )
                    .into()
                }),
            ),
            (tr("Share command", "Команда подключения"), cmd),
        ],
    );
    Ok(())
}
#[derive(Default)]
struct Status {
    peer: Option<PeerInfo>,
    index: Option<(u64, Option<u64>, usize)>,
    bytes: Option<u64>,
    account: Option<String>,
    account_id: Option<String>,
    entries: Vec<vibe_registry::spot::wire::SpotMetaEntry>,
}
fn cached(settings: &Path, s: &SpotRegistryConfig) -> Result<Status> {
    let m = crate::commands::tg::account_manager(settings);
    let mut status = Status::default();
    let Some(a) = m
        .list_accounts()?
        .into_iter()
        .find(|a| match s.account.as_deref() {
            None | Some("default") => a.is_default,
            Some(n) => a.alias == n || a.account_id == n,
        })
    else {
        return Ok(status);
    };
    status.account = Some(safe_label(&a.alias));
    status.account_id = Some(a.account_id.clone());
    let dir = m.layout().account_cache_dir(&a.account_id)?;
    let Ok(children) = std::fs::read_dir(dir) else {
        return Ok(status);
    };
    let file = match mode(s) {
        "raw" => "raw-head.json",
        "plain" => "plain-head.json",
        _ => "head.json",
    };
    for child in children {
        let child = child?;
        if !child.file_type()?.is_dir() {
            continue;
        }
        let path = child.path().join(file);
        if !std::fs::symlink_metadata(&path)
            .is_ok_and(|m| m.is_file() && m.len() <= 16 * 1024 * 1024)
        {
            continue;
        }
        let Ok(head) = serde_json::from_slice::<CachedHead>(&std::fs::read(path)?) else {
            continue;
        };
        if s.repo_id.as_ref() != Some(&head.snapshot.repo_id)
            || head.snapshot.validate(s.repo_id.as_deref()).is_err()
            || child.file_name() != std::ffi::OsStr::new(&head.peer.id.0)
        {
            continue;
        }
        if status.peer.is_some() {
            bail!("ambiguous cached Spot peer");
        }
        status.bytes = Some(m.layout().peer_cache_bytes(&a.account_id, &head.peer.id)?);
        status.index = Some((
            head.snapshot.generation,
            head.pointer
                .msg_id
                .or_else(|| head.part_msg_ids.first().copied()),
            head.snapshot.entries.len(),
        ));
        status.entries = head.snapshot.entries;
        status.peer = Some(head.peer);
    }
    Ok(status)
}
pub(super) fn info(
    ctx: &output::Context,
    settings: &Path,
    path: &Path,
    name: &str,
    offline: bool,
) -> Result<()> {
    let reg = load_spot_registry_section(path, name)?;
    let s = section(&reg)?;
    let status = if offline {
        cached(settings, s)?
    } else {
        let (c, _) = ops::client(settings, path, name, false)?;
        let head = c.resolve_head(None).ok();
        Status {
            bytes: Some(
                c.storage
                    .peer_cache_bytes(&c.account.account_id, &c.peer.id)?,
            ),
            account: Some(safe_label(&c.account.alias)),
            index: head.as_ref().map(|h| {
                (
                    h.snapshot.generation,
                    h.pointer.msg_id.or_else(|| h.part_msg_ids.first().copied()),
                    h.snapshot.entries.len(),
                )
            }),
            peer: Some(c.peer),
            ..Status::default()
        }
    };
    let repo = safe_label(name);
    let id = s.repo_id.as_deref().map(safe_label);
    let depth = s.effective_depth();
    let account = status
        .account
        .unwrap_or_else(|| safe_label(s.account.as_deref().unwrap_or("default")));
    let channel = status
        .peer
        .as_ref()
        .and_then(|p| peer_display_name(&p.title, p.username.as_deref()));
    let kind = status.peer.as_ref().map(|p| match p.kind {
        PeerKind::PublicChannel => ("public channel", "публичный канал"),
        PeerKind::PrivateChannel => ("private channel", "закрытый канал"),
        PeerKind::Supergroup => ("supergroup", "супергруппа"),
        PeerKind::BasicGroup => ("group", "группа"),
        PeerKind::DirectDialog => ("direct dialog", "личный чат"),
    });
    let pointer = if status.index.is_some() {
        if offline { "cached" } else { "verified" }
    } else if offline {
        "not_cached"
    } else {
        "unverified"
    };
    let generation = status.index.map(|x| x.0);
    let msg = status.index.and_then(|x| x.1);
    let packages = status.index.map(|x| x.2);
    if ctx.is_json() {
        return ctx.emit_json(&serde_json::json!({"repo":repo,"repo_id":id,"mode":mode(s),"enabled":reg.enabled,"account":account,"depth":depth,"channel":channel,"kind":kind.map(|k|k.0),"meta_generation":generation,"meta_msg_id":msg,"package_count":packages,"about_pointer":pointer,"cache_bytes":status.bytes,"offline":offline}));
    }
    let index = match status.index {
        Some((g, mid, n)) => format!(
            "{} {g}{} · {}: {n}",
            tr("generation", "поколение"),
            mid.map(|m| format!(" · #{m}")).unwrap_or_default(),
            tr("packages", "пакетов")
        ),
        None if offline => tr("not cached", "нет в кэше").into(),
        None => tr(
            "unverified; check connection or recover META",
            "не проверен; проверьте соединение или восстановите META",
        )
        .into(),
    };
    ui::done(
        ctx,
        tr("Repository status", "Состояние репозитория"),
        &[
            (tr("Repository", "Репозиторий"), repo),
            (
                tr("Status", "Статус"),
                if reg.enabled {
                    tr("enabled", "включён")
                } else {
                    tr("disabled", "отключён")
                }
                .into(),
            ),
            (
                tr("Channel", "Канал"),
                channel.unwrap_or_else(|| "—".into()),
            ),
            (
                tr("Kind", "Тип чата"),
                kind.map(|(en, ru)| tr(en, ru)).unwrap_or("—").into(),
            ),
            (tr("Mode", "Режим"), mode_label(s)),
            (tr("Account", "Аккаунт"), account),
            (
                tr("Depth", "Глубина"),
                if depth == 0 {
                    tr("all", "все").into()
                } else {
                    depth.to_string()
                },
            ),
            ("META", index),
            (
                tr("About pointer", "Указатель в описании"),
                match pointer {
                    "verified" => tr("verified", "проверен"),
                    "cached" => tr("cached", "из кэша"),
                    _ => tr("unverified", "не проверен"),
                }
                .into(),
            ),
            (
                tr("Cache", "Кэш"),
                status
                    .bytes
                    .map(|b| format!("{:.1} {}", b as f64 / 1024., tr("KiB", "КиБ")))
                    .unwrap_or_else(|| "—".into()),
            ),
            (
                tr("Repo ID", "ID репозитория"),
                id.unwrap_or_else(|| "—".into()),
            ),
        ],
    );
    Ok(())
}

/// A peer identity for destructive confirmations, bound to the selected account and verified cache.
/// The identity is never inferred from an alias, URL, channel title, or repository ID.
pub(crate) fn cached_peer(
    settings: &Path,
    reg: &RegistrySection,
) -> Result<(Option<String>, String)> {
    let status = cached(settings, section(reg)?)?;
    let peer = status
        .peer
        .ok_or_else(|| anyhow::anyhow!("no verified offline Spot index"))?;
    Ok((
        peer_display_name(&peer.title, peer.username.as_deref()),
        peer.id.0,
    ))
}
/// Keep the account, peer and entry bound to the same locally verified head.
pub(crate) fn cached_preview_entry(
    settings: &Path,
    reg: &RegistrySection,
    accept: impl Fn(&vibe_registry::spot::wire::SpotMetaEntry) -> bool,
) -> Result<Option<(String, PeerId, vibe_registry::spot::wire::SpotMetaEntry)>> {
    let status = cached(settings, section(reg)?)?;
    Ok(
        match (
            status.account_id,
            status.peer,
            status.entries.into_iter().find(accept),
        ) {
            (Some(account), Some(peer), Some(entry)) => Some((account, peer.id, entry)),
            _ => None,
        },
    )
}
pub(crate) fn cached_catalog(
    settings: &Path,
    reg: &RegistrySection,
) -> Result<(
    Option<String>,
    Vec<vibe_registry::spot::wire::SpotMetaEntry>,
)> {
    let status = cached(settings, section(reg)?)?;
    let peer = status
        .peer
        .ok_or_else(|| anyhow::anyhow!("no verified offline Spot index"))?;
    Ok((
        peer_display_name(&peer.title, peer.username.as_deref()),
        status.entries,
    ))
}
