//! Preview verified historical posts and delete only after explicit consent.
use super::*;
use crate::output::language::Table;
use std::io::IsTerminal;
use vibe_registry::spot::manager::{OrphanKind, execute_channel_gc, plan_channel_gc_with_options};

#[allow(clippy::too_many_arguments)]
pub(super) fn run(
    ctx: &output::Context,
    settings: &Path,
    path: &Path,
    repo: &str,
    dry_run: bool,
    all_archives: bool,
    expected_plan: Option<&str>,
    yes: bool,
    offline: bool,
) -> Result<()> {
    if offline {
        bail!(
            "{}",
            tr(
                "Spot GC requires online verification",
                "Для очистки нужна проверка в Telegram"
            )
        );
    }
    let (client, t) = ops::client(settings, path, repo, false)?;
    let plan = plan_channel_gc_with_options(&client, t.as_ref(), all_archives)?;
    use sha2::{Digest, Sha256};
    // Includes verified head, repository/peer/account and the complete candidate set.
    let fingerprint = format!("{:x}", Sha256::digest(serde_json::to_vec(&plan)?));
    if expected_plan.is_some_and(|expected| expected != fingerprint) {
        bail!(
            "{}",
            tr(
                "GC plan changed; preview again",
                "План очистки изменился; повторите предпросмотр"
            )
        );
    }
    if !ctx.is_json() {
        if plan.orphans.is_empty() {
            ctx.summary(tr("No orphaned posts found", "Лишних постов не найдено"));
        } else {
            let mut table = Table::new(
                [
                    tr("Message", "Сообщение"),
                    tr("File", "Файл"),
                    tr("Kind", "Тип"),
                    tr("Size", "Размер"),
                ]
                .map(String::from)
                .into(),
            );
            for post in &plan.orphans {
                table = table.row(vec![
                    format!("#{}", post.msg_id),
                    post.filename.clone(),
                    match post.kind {
                        OrphanKind::OldMeta => tr("old META", "старый META"),
                        OrphanKind::OrphanedPackage => tr("orphaned package", "осиротевший пакет"),
                    }
                    .into(),
                    format!("{} {}", post.size_bytes, tr("B", "Б")),
                ]);
            }
            ctx.block(&table.render());
        }
    }
    let mut deleted = Vec::new();
    if !dry_run && !plan.orphans.is_empty() {
        if !yes {
            if ctx.is_json()
                || ctx.is_unattended()
                || !std::io::stdin().is_terminal()
                || !crate::commands::tg_prompts::interactive()
            {
                bail!(
                    "{}",
                    tr(
                        "Pass --yes to delete orphaned posts, or --dry-run to preview",
                        "Для удаления передайте --yes, для просмотра — --dry-run"
                    )
                );
            }
            let prompt = format!(
                "{}: {}?",
                tr("Delete orphaned posts", "Удалить лишние посты"),
                plan.orphans.len()
            );
            if crate::commands::tg_prompts::choose(
                &prompt,
                &[
                    tr("Yes, delete", "Да, удалить"),
                    tr("No, cancel", "Нет, отменить"),
                ],
                1,
            ) != Some(0)
            {
                ctx.summary(tr(
                    "Cancelled; no posts deleted",
                    "Отменено; сообщения не удалены",
                ));
                return Ok(());
            }
        }
        deleted = execute_channel_gc(&client, &plan, t.as_ref())?;
    }
    if ctx.is_json() {
        let mut output = serde_json::json!({"repo":repo,"dry_run":dry_run,"meta_generation":plan.meta_generation,"orphans":plan.orphans,"deleted_msg_ids":deleted});
        if ctx.is_captured() {
            output["plan_fingerprint"] = fingerprint.into();
        }
        ctx.emit_json(&output)
    } else {
        if dry_run {
            ctx.summary(tr(
                "Dry run; no posts deleted",
                "Предпросмотр; сообщения не удалены",
            ));
        } else if !plan.orphans.is_empty() {
            ctx.summary(&format!(
                "{}: {}",
                tr("Deleted posts", "Удалено постов"),
                deleted.len()
            ));
        }
        Ok(())
    }
}
