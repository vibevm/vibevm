//! Portable archive and secret-custody witnesses with independent Telegram accounts.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-097#REPO-PROVIDER-PACKAGES");
use std::{collections::BTreeSet, fs, path::Path};
use tempfile::tempdir;
use vibe_core::{
    GlobalRegistryConfig, global_registry::mutate_registry_file_locked, manifest::Manifest,
    spot::SpotAccessFile,
};
use vibe_registry::{
    repo_packages::*,
    spot::{
        accounts::{AccountManager, LoginPrompt, SpotAccountError},
        manager::{create_and_enroll_spot_repo, create_unencrypted_spot_repo},
        peers::{JoinConsentPrompt, SpotPeerError},
        publish::CreateRepoRequest,
        transport::{MockTelegramServer, PeerKind},
        wire,
    },
    vibepkg::*,
};
fn doc(kind: &str, v: &str, entries: &str) -> String {
    format!(
        "[package]\ngroup='org.demo'\nname='bundle'\nversion='{v}'\nkind='{kind}'\ndescription='Fixture'\n{entries}"
    )
}
fn git(alias: &str) -> String {
    format!(
        "[[repository]]\nalias='{alias}'\ntype='github'\nurl='https://example.org/packages'\nindex_url='https://example.org/catalog'\n"
    )
}
fn write(root: &Path, text: &str) {
    fs::write(root.join("vibe.toml"), text).unwrap();
}
#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-097#VIBEPKG-PORTABLE-ARCHIVE"
)]
fn transport_identity_and_private_staging() {
    let src = tempdir().unwrap();
    let out = tempdir().unwrap();
    let p = out.path().join("file");
    write(src.path(), &doc("flow", "1.0.0", ""));
    fs::create_dir(src.path().join("assets")).unwrap();
    fs::write(src.path().join("assets/input"), b"payload").unwrap();
    let (zip, tree) = wire::raw::pack_package_dir_zip(src.path()).unwrap();
    for name in ["target", ".vibe", ".git"] {
        fs::create_dir(src.path().join(name)).unwrap();
        fs::write(src.path().join(name).join("ignored"), "not shipped").unwrap();
    }
    let packed = pack_vibepkg(src.path(), &p, false).unwrap();
    let bytes = fs::read(&p).unwrap();
    assert_eq!(packed.archive_sha256, wire::raw::digest(&bytes));
    assert_eq!(packed.tree_sha256, format!("sha256:{tree}"));
    assert!(pack_vibepkg(src.path(), &p, false).is_err());
    assert_eq!(pack_vibepkg(src.path(), &p, true).unwrap(), packed);
    assert_eq!(fs::read(&p).unwrap(), bytes);
    let stored = extract_verified_archive(&p)
        .unwrap()
        .into_store(&out.path().join("store"))
        .unwrap();
    assert!(stored.cache_dir.join("assets/input").is_file());
    fs::write(&p, &zip).unwrap();
    let stage = extract_verified_archive(&p).unwrap();
    assert_eq!(stage.tree_sha256, packed.tree_sha256);
    assert_ne!(stage.archive_sha256, packed.archive_sha256);
    assert_eq!(stage.archive_sha256, wire::raw::digest(&zip));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            stage
                .stage_dir
                .path()
                .metadata()
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o700
        );
    }
    fs::write(&p, &bytes[..bytes.len() - 6]).unwrap();
    assert!(extract_verified_archive(&p).is_err());
    fs::File::create(&p)
        .unwrap()
        .set_len((256 << 20) + 1)
        .unwrap();
    assert!(extract_verified_archive(&p).is_err());
}
struct Prompt(&'static str);
impl LoginPrompt for Prompt {
    fn prompt_phone(&mut self) -> Result<Option<String>, SpotAccountError> {
        Ok(Some(self.0.into()))
    }
    fn prompt_code(&mut self) -> Result<Option<String>, SpotAccountError> {
        Ok(Some("111".into()))
    }
    fn prompt_2fa_password(&mut self) -> Result<Option<String>, SpotAccountError> {
        Ok(None)
    }
}
impl JoinConsentPrompt for Prompt {
    fn confirm_join(&mut self, _: &str, _: PeerKind) -> Result<bool, SpotPeerError> {
        Ok(true)
    }
}
fn request(alias: &str, id: &str) -> CreateRepoRequest {
    CreateRepoRequest {
        alias: alias.into(),
        title: alias.into(),
        kind: PeerKind::PrivateChannel,
        data_endpoint: None,
        initial_about: String::new(),
        repo_id: Some(id.into()),
        op_id: None,
        export_access_to: None,
    }
}
fn install(
    settings: &Path,
    stage: &VerifiedArchiveStage,
    online: Option<RepoSpotOnline<'_>>,
) -> Result<InstalledRepoPackageReceipt, vibe_registry::RegistryError> {
    enroll_repo_package(
        settings,
        &settings.join("registry.toml"),
        &BTreeSet::new(),
        stage.stage_dir.path(),
        &stage.manifest,
        &stage.tree_sha256,
        &stage.origin_locator,
        false,
        online,
    )
}
fn consumer_stage(root: &Path, archive: &Path) -> VerifiedArchiveStage {
    pack_vibepkg(root, archive, true).unwrap();
    extract_verified_archive(archive).unwrap()
}
fn public_clean(settings: &Path, secrets: &[&str]) {
    for path in [
        settings.join("registry.toml"),
        settings.join("repos"),
        settings.join("cache"),
    ] {
        if !path.exists() {
            continue;
        }
        for e in walkdir::WalkDir::new(path) {
            let e = e.unwrap();
            if e.file_type().is_file() {
                let bytes = fs::read(e.path()).unwrap();
                for s in secrets {
                    assert!(
                        !bytes.windows(s.len()).any(|w| w == s.as_bytes()),
                        "secret in public surface"
                    );
                }
            }
        }
    }
}
#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-097#REPO-PROVIDER-PACKAGES")]
fn fake_telegram_batch_upgrade_export_and_reference_counted_uninstall() {
    let a = tempdir().unwrap();
    let b = tempdir().unwrap();
    let c = tempdir().unwrap();
    let source = tempdir().unwrap();
    let out = tempdir().unwrap();
    let server = MockTelegramServer::new();
    for (id, phone, home) in [
        ("author", "+501", a.path()),
        ("reader", "+502", b.path()),
        ("third", "+503", c.path()),
    ] {
        server.add_user(id, phone, id, "111", None).unwrap();
        AccountManager::for_transport(home, &server)
            .login_interactive(None, &mut Prompt(phone), &server)
            .unwrap();
    }
    let accounts = AccountManager::for_transport(a.path(), &server);
    let mut sealed = request("sealed", "sealed-repo");
    let access_file = source.path().join("spot-access.json");
    sealed.export_access_to = Some(access_file.clone());
    let ar = a.path().join("registry.toml");
    create_and_enroll_spot_repo(
        &accounts,
        &ar,
        &sealed,
        None,
        false,
        &mut Prompt(""),
        false,
        &server,
    )
    .unwrap();
    let acc: SpotAccessFile = serde_json::from_slice(&fs::read(&access_file).unwrap()).unwrap();
    let plain = create_unencrypted_spot_repo(
        &accounts,
        &ar,
        &request("plain", "plain-repo"),
        None,
        false,
        &mut Prompt(""),
        false,
        &server,
        true,
    )
    .unwrap();
    let invite = fs::read_to_string(
        a.path()
            .join("tg/private/locators/plain")
            .join(&plain.repo_id),
    )
    .unwrap();
    let enc = "[[repository]]\nalias='sealed'\ntype='spot'\naccess_file='spot-access.json'\n";
    let raw =
        format!("[[repository]]\nalias='plain'\ntype='spot'\ncarrier='raw'\nurl='{invite}'\n");
    write(
        source.path(),
        &doc("repo", "1.0.0", &format!("{enc}{raw}{}", git("catalog"))),
    );
    let arch = out.path().join("bundle.vibepkg");
    let stage = consumer_stage(source.path(), &arch);
    assert!(
        extract_verified_archive(&arch)
            .unwrap()
            .into_store(&b.path().join("cache"))
            .is_err()
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(arch.metadata().unwrap().permissions().mode() & 0o777, 0o600);
    }
    let br = b.path().join("registry.toml");
    let recorded = || server.recorded_calls().unwrap().len();
    let before = recorded();
    assert!(install(b.path(), &stage, None).is_err());
    mutate_registry_file_locked(&br, |cfg| {
        cfg.registries
            .push(vibe_core::manifest::RegistrySection::new(
                "catalog",
                "file:///manual",
            ));
        Ok(())
    })
    .unwrap();
    let enroll = |home: &Path, s: &VerifiedArchiveStage| {
        install(
            home,
            s,
            Some(RepoSpotOnline {
                account_alias: None,
                transport: &server,
                join_consent: &mut Prompt(""),
            }),
        )
    };
    assert!(enroll(b.path(), &stage).is_err());
    assert_eq!(recorded(), before);
    assert!(!b.path().join("tg/private/keys").exists());
    mutate_registry_file_locked(&br, |cfg| {
        cfg.registries.clear();
        Ok(())
    })
    .unwrap();
    let receipt = enroll(b.path(), &stage).unwrap();
    let keys = b.path().join("tg/private/keys");
    let old_key = keys.join(format!(
        "{}.json",
        receipt.owned_registries[0].spot_key_ref.as_ref().unwrap()
    ));
    assert!(old_key.is_file());
    assert!(
        b.path()
            .join("tg/private/locators/plain/plain-repo")
            .is_file()
    );
    public_clean(
        b.path(),
        &[&acc.key_b64.0, &invite, &acc.invite.as_ref().unwrap().0],
    );
    mutate_registry_file_locked(&br, |cfg| {
        assert!(
            cfg.registries
                .iter()
                .all(|r| r.provided_by.as_deref() == Some("org.demo/bundle@1.0.0"))
        );
        let git = cfg
            .registries
            .iter_mut()
            .find(|r| r.name == "catalog")
            .unwrap();
        assert_eq!(
            git.index_url.as_deref(),
            Some("https://example.org/catalog")
        );
        git.enabled = false;
        Ok(())
    })
    .unwrap();
    let export = out.path().join("export");
    for alias in ["sealed", "plain"] {
        export_spot_repo_package(
            b.path(),
            &br,
            alias,
            &receipt.group,
            "roundtrip",
            &receipt.version,
            None,
            &export,
            true,
        )
        .unwrap();
        let fresh = extract_verified_archive(&export).unwrap();
        let again = enroll(c.path(), &fresh).unwrap();
        assert_eq!(again.owned_registries[0].alias, alias);
        uninstall_repo_package(
            c.path(),
            &c.path().join("registry.toml"),
            "roundtrip",
            false,
        )
        .unwrap();
    }
    write(
        source.path(),
        &doc("repo", "1.1.0", &format!("{enc}{}", git("catalog"))),
    );
    let next = consumer_stage(source.path(), &arch);
    let upgraded = enroll(b.path(), &next).unwrap();
    assert!(!old_key.exists());
    assert!(
        !b.path()
            .join("tg/private/locators/plain/plain-repo")
            .exists()
    );
    assert_eq!(
        list_installed_repo_packages(b.path()).unwrap(),
        vec![upgraded.clone()]
    );
    let shared = keys.join(format!(
        "{}.json",
        upgraded.owned_registries[0].spot_key_ref.as_ref().unwrap()
    ));
    mutate_registry_file_locked(&br, |cfg| {
        assert!(
            !cfg.registries
                .iter()
                .find(|r| r.name == "catalog")
                .unwrap()
                .enabled
        );
        assert!(
            cfg.registries
                .iter()
                .all(|r| r.provided_by.as_deref() == Some("org.demo/bundle@1.1.0"))
        );
        let mut manual = cfg.registries[0].clone();
        manual.name = "manual".into();
        manual.provided_by = None;
        cfg.registries.push(manual);
        Ok(())
    })
    .unwrap();
    uninstall_repo_package(b.path(), &br, "org.demo/bundle", false).unwrap();
    assert!(shared.exists());
    assert!(list_installed_repo_packages(b.path()).unwrap().is_empty());
    assert_eq!(
        GlobalRegistryConfig::load_from(&br)
            .unwrap()
            .registries
            .len(),
        1
    );
}
#[test]
fn access_errors_and_origin_are_secret_free() {
    let src = tempdir().unwrap();
    let out = tempdir().unwrap();
    let canary = "sensitive-invalid-key-canary";
    let text = doc(
        "repo",
        "1.0.0",
        "[[repository]]\ntype='spot'\nalias='x'\naccess_file='access.json'\n",
    );
    write(src.path(), &text);
    fs::write(
        src.path().join("access.json"),
        format!("{{\"{canary}\": false}}"),
    )
    .unwrap();
    let err = pack_vibepkg(src.path(), &out.path().join("out"), false).unwrap_err();
    assert!(!format!("{err:?}").contains(canary));
    assert!(!out.path().join("out").exists());
    write(src.path(), &doc("repo", "1.0.0", &git("work")));
    let manifest = Manifest::read(src.path().join("vibe.toml")).unwrap();
    let reg = out.path().join("registry.toml");
    let hash = format!("sha256:{}", "a".repeat(64));
    let r = enroll_repo_package(
        out.path(),
        &reg,
        &Default::default(),
        src.path(),
        &manifest,
        &hash,
        "https://t.me/+sensitive-invalid-key-canary",
        true,
        None,
    )
    .unwrap();
    assert_eq!(r.source_origin, "local");
    public_clean(out.path(), &[canary]);
    uninstall_repo_package(out.path(), &reg, "bundle", true).unwrap();
    let cfg = GlobalRegistryConfig::load_from(&reg).unwrap();
    assert!(cfg.registries[0].provided_by.is_none());
}
