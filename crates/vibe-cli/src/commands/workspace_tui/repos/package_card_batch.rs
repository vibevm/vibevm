//! Validate the entire draft before returning any operations to the runner.
use std::{collections::BTreeMap, path::PathBuf};

use super::{PackageCard, PendingAction};
use crate::commands::{tg_i18n::UiLang, workspace_tui::repos::actions::ActionKind};

impl PackageCard {
    pub(super) fn build_batch(&mut self, lang: UiLang) -> Result<Vec<PendingAction>, String> {
        let error = |en, ru| lang.tr(en, ru).to_owned();
        if !self.writable() {
            return Err(error(
                "This repository is read only",
                "Этот репозиторий доступен только для чтения",
            ));
        }
        let caption = self.caption_changed();
        let description = self.description != self.package.description;
        let cover = !self.image.trim().is_empty();
        let mut message = BTreeMap::new();
        if caption {
            self.message.append_values(&mut message)?;
            if message.is_empty() {
                return Err(error(
                    "Clearing the caption is not supported by this backend",
                    "Этот бэкенд не поддерживает очистку подписи",
                ));
            }
        }
        if description && self.description.trim().is_empty() {
            return Err(error(
                "Clearing the META description is not supported",
                "Очистка описания META не поддерживается",
            ));
        }
        if !self.replace && (self.zip || self.delete_old) {
            return Err(error(
                "Enable archive replacement or disable its options",
                "Включите замену архива или отключите её параметры",
            ));
        }
        if self.zip && self.repo.kind != super::super::data::RepoKind::SpotRaw {
            return Err(error(
                "ZIP replacement requires a raw Spot repository",
                "ZIP-замена требует raw Spot-репозиторий",
            ));
        }
        let image = self.resolved_path(&self.image);
        if cover {
            // File probing belongs to input/confirmation, never the render pass.
            let raw = self.replace && self.repo.kind == super::super::data::RepoKind::SpotRaw;
            crate::commands::tg_message::validate_image_file(&image, raw).map_err(|_| {
                error(
                    "Cover image is missing or unsupported",
                    "Файл обложки отсутствует или не поддерживается",
                )
            })?;
        }
        if self.replace {
            let dir = self.resolved_path(&self.package_dir);
            self.validate_manifest(&dir, lang)?;
            let mut values = message;
            if !caption {
                // Preserve the known caption rather than silently reverting to manifest defaults.
                if self.package.description.trim().is_empty() {
                    return Err(error(
                        "Enter a caption before replacing this archive",
                        "Укажите подпись перед заменой этого архива",
                    ));
                }
                values.insert("message".into(), self.package.description.clone());
            }
            values.insert("package_dir".into(), dir.to_string_lossy().into_owned());
            values.insert("replace".into(), "true".into());
            add_toggle(&mut values, "zip", self.zip);
            add_toggle(&mut values, "delete_old", self.delete_old);
            add_toggle(&mut values, "new_meta", self.new_meta);
            if cover {
                values.insert("image".into(), image.to_string_lossy().into_owned());
            }
            let mut actions = vec![ActionKind::Publish.pending(self.target.clone(), values)];
            // Publish derives META from the caption; restore an independent
            // description explicitly in a second operation, never drop the draft.
            if description
                || (caption
                    && (self.message.mode == super::super::message_source::MessageMode::File
                        || self.description != self.message.text_buffer))
            {
                if self.description.trim().is_empty() {
                    return Err(error(
                        "Clearing the META description is not supported",
                        "Очистка описания META не поддерживается",
                    ));
                }
                let mut meta = BTreeMap::new();
                meta.insert("description".into(), self.description.clone());
                actions.push(ActionKind::UpdateMeta.pending(self.target.clone(), meta));
            }
            return Ok(actions);
        }
        let mut actions = Vec::new();
        if caption {
            actions.push(ActionKind::EditCaption.pending(self.target.clone(), message));
        }
        if description || cover || self.new_meta {
            let mut values = BTreeMap::new();
            if description || (self.new_meta && !cover) {
                if self.description.trim().is_empty() {
                    return Err(error(
                        "New META needs a description or cover image",
                        "Для нового META нужно описание или обложка",
                    ));
                }
                values.insert("description".into(), self.description.clone());
            }
            if cover {
                values.insert("image".into(), image.to_string_lossy().into_owned());
            }
            add_toggle(&mut values, "new_meta", self.new_meta);
            actions.push(ActionKind::UpdateMeta.pending(self.target.clone(), values));
        }
        Ok(actions)
    }

    fn resolved_path(&self, raw: &str) -> PathBuf {
        let path = PathBuf::from(raw);
        if path.is_absolute() {
            path
        } else {
            self.root.join(path)
        }
    }

    fn validate_manifest(&self, dir: &std::path::Path, lang: UiLang) -> Result<(), String> {
        let invalid = || {
            lang.tr(
                "Replacement requires a readable vibe.toml for this exact package version",
                "Для замены нужен читаемый vibe.toml именно этой версии пакета",
            )
            .to_owned()
        };
        let path = dir.join("vibe.toml");
        if std::fs::metadata(&path).map_err(|_| invalid())?.len() > 1024 * 1024 {
            return Err(invalid());
        }
        let text = std::fs::read_to_string(path).map_err(|_| invalid())?;
        let manifest = vibe_core::manifest::Manifest::parse_str(&text).map_err(|_| invalid())?;
        let package = manifest.package.ok_or_else(invalid)?;
        if package.group.as_str() != self.package.group
            || package.name != self.package.name
            || package.version.to_string() != self.package.version
        {
            return Err(lang
                .tr(
                    "Replacement manifest coordinate differs from the pinned package",
                    "Координата манифеста замены отличается от выбранного пакета",
                )
                .into());
        }
        Ok(())
    }
}

fn add_toggle(values: &mut BTreeMap<String, String>, key: &str, enabled: bool) {
    if enabled {
        values.insert(key.into(), "true".into());
    }
}
