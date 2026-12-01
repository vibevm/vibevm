//! Typed, bounded batch inputs and consolidated publication reports.
use super::*;
use anyhow::{Context as _, ensure};
use serde::Deserialize;
use std::io::Read;
use vibe_registry::spot::publish::{BatchPublishItem, BatchPublishOutcome, BatchPublishRequest};

const MAX_ITEMS: usize = 256;
const MAX_FILE_BYTES: usize = 1024 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BatchFile {
    items: Vec<Item>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Item {
    package_dir: PathBuf,
    #[serde(default)]
    filename: Option<String>,
    #[serde(default, alias = "image", alias = "custom_cover_png")]
    cover: Option<PathBuf>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    message: Option<String>,
    #[serde(default)]
    message_file: Option<PathBuf>,
    #[serde(default)]
    replace: bool,
    #[serde(default)]
    delete_old: bool,
    #[serde(default)]
    zip: bool,
}

pub(super) fn load_items(path: &Path) -> Result<Vec<BatchPublishItem>> {
    ensure!(
        !path.as_os_str().is_empty(),
        "--batch-file requires a nonempty path"
    );
    let meta = std::fs::metadata(path).context(tr(
        "Cannot read batch file; pass an existing regular UTF-8 JSON file",
        "Не удалось прочитать файл пакета; укажите существующий обычный UTF-8 JSON-файл",
    ))?;
    ensure!(meta.is_file(), "--batch-file must be a regular file");
    ensure!(
        meta.len() <= MAX_FILE_BYTES as u64,
        "batch file exceeds 1 MiB"
    );
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take((MAX_FILE_BYTES + 1) as u64)
        .read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= MAX_FILE_BYTES, "batch file exceeds 1 MiB");
    let input: BatchFile = serde_json::from_slice(&bytes).context(tr(
        "Invalid batch JSON; expected an object with an items array",
        "Некорректный JSON пакета; ожидается объект с массивом items",
    ))?;
    check_count(input.items.len())?;
    let base = path.parent().unwrap_or_else(|| Path::new("."));
    input
        .items
        .into_iter()
        .enumerate()
        .map(|(index, mut item)| {
            item.package_dir = resolve(base, item.package_dir)?;
            item.cover = item.cover.map(|p| resolve(base, p)).transpose()?;
            item.message_file = item.message_file.map(|p| resolve(base, p)).transpose()?;
            convert(item)
                .with_context(|| format!("{} {}", tr("Batch item", "Элемент пакета"), index + 1))
        })
        .collect()
}

fn resolve(base: &Path, path: PathBuf) -> Result<PathBuf> {
    ensure!(
        !path.as_os_str().is_empty(),
        "batch item paths must not be empty"
    );
    Ok(if path.is_absolute() {
        path
    } else {
        base.join(path)
    })
}

fn check_count(count: usize) -> Result<()> {
    ensure!(
        (1..=MAX_ITEMS).contains(&count),
        "batch must contain 1–256 items"
    );
    Ok(())
}

fn convert(item: Item) -> Result<BatchPublishItem> {
    ensure!(
        !item.delete_old || item.replace,
        "delete_old requires replace"
    );
    ensure!(
        usize::from(item.message.is_some())
            + usize::from(item.message_file.is_some())
            + usize::from(item.description.is_some())
            <= 1,
        "choose only one of message, message_file, description"
    );
    ensure!(
        item.package_dir.is_dir(),
        "package_dir must be an existing directory"
    );
    let manifest = vibe_core::manifest::Manifest::read(item.package_dir.join("vibe.toml"))?;
    manifest.require_package()?;
    if let Some(filename) = item.filename.as_deref() {
        vibe_registry::spot::wire::validate_spot_filename(filename)?;
    }
    if let Some(description) = item.description.as_deref() {
        ensure!(description.len() <= 64 * 1024, "description exceeds 64 KiB");
    }
    if let Some(path) = item.message_file.as_deref() {
        ensure!(
            path.is_file(),
            "message_file must be an existing regular file"
        );
    }
    let note =
        crate::commands::tg_message::load(item.message.as_deref(), item.message_file.as_deref())?;
    Ok(BatchPublishItem {
        package_dir: item.package_dir,
        filename: item.filename,
        custom_cover_png: item.cover,
        description: note.as_ref().map(|n| n.text.clone()).or(item.description),
        entities: note.map(|n| n.entities).unwrap_or_default(),
        replace: item.replace,
        delete_old: item.delete_old,
        zip: item.zip,
    })
}

#[allow(clippy::too_many_arguments)]
pub(super) fn shared_items(
    paths: Vec<PathBuf>,
    filename: Option<String>,
    cover: Option<PathBuf>,
    description: Option<String>,
    message: Option<String>,
    message_file: Option<PathBuf>,
    replace: bool,
    delete_old: bool,
    zip: bool,
) -> Result<Vec<BatchPublishItem>> {
    check_count(paths.len())?;
    paths
        .into_iter()
        .map(|package_dir| {
            convert(Item {
                package_dir,
                filename: filename.clone(),
                cover: cover.clone(),
                description: description.clone(),
                message: message.clone(),
                message_file: message_file.clone(),
                replace,
                delete_old,
                zip,
            })
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
pub(super) fn run(
    ctx: &output::Context,
    settings: &Path,
    reg_path: &Path,
    repo: String,
    items: Vec<BatchPublishItem>,
    new_meta: bool,
    delay_min_ms: u64,
    delay_max_ms: u64,
    offline: bool,
) -> Result<()> {
    check_count(items.len())?;
    let reg = load_spot_registry_section(reg_path, &repo)?;
    let is_raw = reg.spot.as_ref().and_then(|s| s.carrier).is_some();
    // Validate every local image before authentication or opening a transport.
    for (index, item) in items.iter().enumerate() {
        if let Some(path) = item.custom_cover_png.as_deref() {
            crate::commands::tg_message::validate_image_file(path, is_raw)
                .with_context(|| format!("{} {}", tr("Batch item", "Элемент пакета"), index + 1))?;
        }
    }
    let transport = open_spot_transport(settings, offline)?;
    crate::commands::tg_auth::ensure_for_command(
        settings,
        reg.spot.as_ref().and_then(|s| s.account.as_deref()),
        transport.as_ref(),
    )?;
    let client = SpotCatalogClient::open(&reg, settings, transport.clone(), offline, None)?;
    let req = BatchPublishRequest {
        repo_id: client.repo_id.clone(),
        peer_id: client.peer.id.clone(),
        items,
        new_meta,
        delay_min_ms,
        delay_max_ms,
        max_chunk_plaintext: 1024 * 1024,
    };
    let outcome = vibe_registry::spot::publish::publish_batch_with_repo_label(
        &client.account,
        &client.storage,
        &client.key,
        &req,
        offline,
        transport.as_ref(),
        Some(&client.repo_context()),
    )?;
    if ctx.is_json() {
        let mut report = serde_json::to_value(&outcome)?;
        report["repo"] = serde_json::Value::String(repo);
        return ctx.emit_json(&report);
    }
    human_report(ctx, &repo, &outcome);
    Ok(())
}

fn human_report(ctx: &output::Context, repo: &str, outcome: &BatchPublishOutcome) {
    use crate::output::language::Table;
    ui::done(
        ctx,
        tr("Batch publication report", "Отчёт о публикации пакета"),
        &[
            (tr("Repository", "Репозиторий"), repo.to_owned()),
            ("META", outcome.meta_generation.to_string()),
            (
                tr("Published", "Опубликовано"),
                outcome.succeeded.len().to_string(),
            ),
            (tr("Failed", "Ошибки"), outcome.failed.len().to_string()),
            (
                tr("Old messages deleted", "Старых сообщений удалено"),
                outcome.deleted_old_msg_ids.len().to_string(),
            ),
        ],
    );
    let mut rows = Vec::new();
    for item in &outcome.succeeded {
        rows.push((
            item.index,
            vec![
                item.index.to_string(),
                format!("{}/{}@{}", item.group, item.name, item.version),
                tr("published", "опубликовано").to_owned(),
                item.part_msg_ids.len().to_string(),
            ],
        ));
    }
    for item in &outcome.failed {
        rows.push((
            item.index,
            vec![
                item.index.to_string(),
                tr("Package", "Пакет").to_owned(),
                tr("failed", "ошибка").to_owned(),
                item.error.clone(),
            ],
        ));
    }
    rows.sort_by_key(|(index, _)| *index);
    let mut table = Table::new(vec![
        "#".into(),
        tr("Package", "Пакет").into(),
        tr("Status", "Статус").into(),
        tr("Parts / error", "Части / ошибка").into(),
    ]);
    for (_, row) in rows {
        table = table.row(row);
    }
    ctx.block(&table.render());
    for error in &outcome.cleanup_errors {
        ctx.block(&format!(
            "{}: {error}",
            tr("Cleanup warning", "Предупреждение очистки")
        ));
    }
}
