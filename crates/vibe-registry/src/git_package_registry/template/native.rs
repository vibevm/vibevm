use super::*;
use crate::git_backend::PayloadBytes;
use crate::git_failure::GitOperation;
use crate::templates::ActiveTemplate;

impl GitPerPackageRegistry {
    pub(super) fn refresh_template_revision_native(
        &self,
        group: &Group,
        name: &str,
        template: &ActiveTemplate,
        tag: &str,
    ) -> Result<(), RegistryError> {
        self.ensure_token_loaded()?;
        let absolute = |path: &Path| {
            std::path::absolute(path).map_err(|source| RegistryError::Io {
                path: path.into(),
                source,
            })
        };
        let root = absolute(&self.cache_root)?;
        let io = |source| RegistryError::Io {
            path: root.clone(),
            source,
        };
        fs::create_dir_all(&root).map_err(io)?;
        let destination = absolute(&template.tree)?;
        let refuse = |reason: &str| RegistryError::PreparedInPlace {
            path: destination.clone(),
            reason: format!("{} revision {tag}: {reason}", template.coordinate()),
        };
        let (primary, mirrors) = self.package_urls(group, name)?;
        let mut candidates = std::iter::once(primary).chain(mirrors).peekable();
        while let Some(url) = candidates.next() {
            let plain = strip_git_plus_prefix(&url);
            let authenticated = self.selected_credentialed_url(plain)?;
            let temporary = tempfile::tempdir_in(&root).map_err(io)?;
            let objects = temporary.path().join("objects.git");
            let fetch_error =
                |err| self.git_failure(GitOperation::fetch_package(group, name, tag), plain, err);
            let token = match self
                .backend
                .prepare_native_source(&authenticated, tag, None, &objects)
                .map_err(fetch_error)
            {
                Ok(Some(token)) => token,
                Ok(None) => {
                    return Err(refuse(
                        "native source capability unavailable for template revision",
                    ));
                }
                Err(err)
                    if candidates.peek().is_some()
                        && (excluded_route(&err)
                            || !super::super::route::terminal_lookup_error(&err)) =>
                {
                    continue;
                }
                Err(err) => return Err(err),
            };
            let bytes = self
                .backend
                .file_at_commit(&objects, &token.revision().commit, Manifest::FILENAME)
                .map_err(fetch_error)?;
            let text = std::str::from_utf8(&bytes)
                .map_err(|_| refuse("template manifest is not UTF-8"))?;
            if !crate::templates::declares_template(text)
                || crate::templates::declared_version(text).as_ref() != Some(&template.revision)
                || text != template.template_toml
            {
                return Err(refuse(
                    "fetched template revision does not match the manifest selected during discovery",
                ));
            }
            let revision = token.bind(&destination).map_err(fetch_error)?;
            let stage = self
                .backend
                .stage_native_materialisation(&objects, &revision, PayloadBytes::Verbatim)
                .map_err(fetch_error)?
                .ok_or_else(|| refuse("native staging unavailable for template revision"))?;
            return self.publish_native_cache(&stage, &destination);
        }
        Err(refuse("no source for template revision"))
    }
}
