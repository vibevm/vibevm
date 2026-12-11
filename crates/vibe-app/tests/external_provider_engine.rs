//! Exercise RPC through the installed launcher, not a mock transport.
#![cfg(unix)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-097#EXTERNAL-PACKAGE-PROVIDER-PROTOCOL"
);
use sha2::{Digest, Sha256};
use std::{
    cell::RefCell,
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use vibe_app::{provider::*, *};
use vibe_core::{
    global_registry::GlobalRegistryConfig,
    manifest::{Manifest, ProviderRegistryConfig},
};
const PY: &str = r#"import json, os, sys, time
from pathlib import Path
assert sys.argv[1:] == ['--vibe-provider-rpc']
assert Path.home() == Path(os.environ['TMPDIR']) and Path.home().name == 'arcade'
assert set(os.environ) <= {'PATH','PATHEXT','SystemRoot','SYSTEMDRIVE','WINDIR','PYTHONIOENCODING','PYTHONUTF8','LANG','HOME','USERPROFILE','TMPDIR','TEMP','TMP','LC_CTYPE','PWD','SHLVL','_'}
p = Path.home() / 'calls'; r = json.load(sys.stdin); op=r['op']; proto='vibe-pkg-provider/1'
assert r.pop('protocol') == proto
with p.open('a') as f: print(op,file=f)
out={'protocol':proto,'ok':True}; q=r.get('query',''); v='1.0.0' if '1.0.0' in (r.get('version_req') or '') else '1.1.0'
if q=='oversize': print('x'*(2*1024*1024+10));sys.exit()
if q=='stderr': sys.stderr.write('x'*(256*1024+10));sys.exit()
if q=='timeout': (p.parent/'pid').write_text(str(os.getpid()));time.sleep(60)
if q=='missing': out.update(ok=False,code='not_found',message='SECRET')
elif q=='fail': out.update(ok=False,code='other',message='SECRET')
elif op=='info': out.update(provider_id='arcade',title='Arcade',capabilities=['search','install'])
elif op=='search': out['hits']=[dict(external_id='1001',name='snake',version=v,title='Snake',description='Test game',keywords=['game'])]
elif op=='versions': out.update(name='snake',versions=['1.0.0','1.1.0'])
elif op=='resolve': out.update(name='snake',version=v,external_id=q,title='Snake',license='UPL-1.0',commands=[dict(name='snake',executable='command:python3',args=['$app_root/snake.py'])])
elif op=='install':
 assert r['offline'] is False
 print(json.dumps(dict(event='progress',message='staging',bytes=2,total=4)),flush=True)
 root=Path(r['stage_dir']);(root/'snake.py').write_text('print('+repr(r['version'])+')\n');out['installed_files']=['snake.py']
 if r['external_id']=='symlink': (root/'link').symlink_to('snake.py')
elif op=='uninstall': assert Path(r['app_root'],'snake.py').is_file()
print(json.dumps(out))
"#;
fn archive(path: &Path) {
    let mut t = tar::Builder::new(flate2::write::GzEncoder::new(
        fs::File::create(path).unwrap(),
        flate2::Compression::default(),
    ));
    for (name, content) in [
        ("store.py", PY),
        (
            "store.sh",
            "#!/bin/sh\nexec python3 \"${0%/*}/store.py\" \"$@\"\n",
        ),
    ] {
        let mut h = tar::Header::new_gnu();
        h.set_mode(0o755);
        h.set_size(content.len() as u64);
        t.append_data(&mut h, name, content.as_bytes()).unwrap();
    }
    t.into_inner().unwrap().finish().unwrap();
}
struct Fixture {
    _dir: tempfile::TempDir,
    home: SettingsRoot,
    reg: PathBuf,
    key: String,
    cfg: ProviderRegistryConfig,
    manifest: Manifest,
}
impl Fixture {
    fn new(shell: bool) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let home = SettingsRoot::new(&dir.path().join("home"));
        let reg = dir.path().join("registry.toml");
        let root = dir.path().join("package");
        fs::create_dir(&root).unwrap();
        let payload = root.join("provider.tgz");
        archive(&payload);
        let hash = format!("{:x}", Sha256::digest(fs::read(payload).unwrap()));
        let launcher = if shell {
            "executable='$app_root/store.sh'"
        } else {
            "executable='command:python3'\nargs=['$app_root/store.py']"
        };
        let text = format!(
            r#"[package]
group='org.fixture'
name='store'
version='1.0.0'
kind='app'
[application]
id='store'
[[package_provider]]
id='arcade'
title='Arcade'
namespace_group='io.arcade'
protocol='vibe-pkg-provider/1'
capabilities=['search','versions','resolve','install','uninstall']
transport={{kind='cli',launcher='store'}}
[[installer_options]]
id='local'
name='Local'
platform='{}'
platform_name='Test'
arch='{}'
[installer_options.installation]
type='tar_gz'
source='provider.tgz'
sha256='{hash}'
[[installer_options.launchers]]
id='store'
name='Store'
kind='command'
{launcher}
"#,
            detected_platform().unwrap(),
            detected_arch()
        );
        fs::write(root.join("vibe.toml"), text).unwrap();
        let manifest = Manifest::read(root.join("vibe.toml")).unwrap();
        let pkg = from_manifest(
            manifest.clone(),
            root,
            PackageCoordinate {
                group: "org.fixture".into(),
                name: "store".into(),
                version: "1.0.0".into(),
            },
        )
        .unwrap();
        let key = pkg.package.key();
        apply(&home, &pkg);
        assert_eq!(
            sync_installed_provider_registries(&home, &reg, &key, &manifest).unwrap(),
            ["arcade"]
        );
        let cfg = GlobalRegistryConfig::load_from(&reg)
            .unwrap()
            .registries
            .remove(0)
            .provider
            .unwrap();
        Self {
            _dir: dir,
            home,
            reg,
            key,
            cfg,
            manifest,
        }
    }
    fn client(&self) -> BoundProviderClient {
        BoundProviderClient::open(&self.home, &self.cfg, true).unwrap()
    }
    fn runtime(&self) -> PathBuf {
        self.home.path().join("providers/runtime/arcade")
    }
}
fn apply(home: &SettingsRoot, pkg: &ResolvedPackage) {
    let ctx = context(home);
    install(
        &ctx,
        pkg,
        &InstallRequest::default().with_launcher_mode(LauncherMode::Script),
    )
    .unwrap();
}
fn context(home: &SettingsRoot) -> OperationContext<'_> {
    static PROGRESS: std::sync::LazyLock<vibe_core::progress::Progress> =
        std::sync::LazyLock::new(Default::default);
    OperationContext {
        settings: home,
        http_client: None,
        download_headers: None,
        import_scope: None,
        missing_command: None,
        json: false,
        offline: true,
        chooser: None,
        proxy_image: Path::new("/bin/false"),
        facts: Default::default(),
        feature_chooser: None,
        parameter_prompt: None,
        license_prompt: None,
        on_plan: None,
        on_notice: None,
        progress: &PROGRESS,
        quiet_children: true,
        panel: None,
        on_step_log: None,
        interrupt: None,
        agent: Default::default(),
        resolver: None,
        resolver_scope: Default::default(),
        source_reader: None,
        environment: None,
        search_path: None,
        user_config: None,
    }
}
#[test]
fn lifecycle() {
    let f = Fixture::new(false);
    let c = f.client();
    assert_eq!(c.info(false).unwrap().provider_id, "arcade");
    assert_eq!(
        c.search("snake", 20, false).unwrap()[0].group,
        f.cfg.namespace_group
    );
    assert_eq!(c.versions("snake", false).unwrap().len(), 2);
    let calls = f.runtime().join("calls");
    let mut records = vec![];
    for v in ["1.0.0", "1.1.0"] {
        let r = c
            .resolve(
                "1001",
                Some(&format!("={v}").parse().unwrap()),
                detected_platform().unwrap(),
                detected_arch(),
                false,
            )
            .unwrap();
        let progress = RefCell::new(Vec::new());
        let pkg = c
            .stage_resolved_package(
                &r,
                detected_platform().unwrap(),
                detected_arch(),
                false,
                Some(&|e| progress.borrow_mut().push(e)),
            )
            .unwrap();
        assert_eq!(progress.borrow()[0].bytes, Some(2));
        if records.is_empty() {
            apply(&f.home, &pkg);
        } else {
            update(
                &context(&f.home),
                &pkg,
                &InstallRequest::default().with_launcher_mode(LauncherMode::Script),
            )
            .unwrap();
        }
        convert(
            &f.home,
            &ConvertOptions {
                target: ConvertTarget::Package(pkg.package.key()),
                to: LauncherMode::Script,
                force: true,
                dry_run: false,
            },
            Some(Path::new("/bin/false")),
        )
        .unwrap();
        let rec = ProviderInstallationRecord {
            installation_key: pkg.package.key(),
            provider_id: r.provider_id,
            provider_package: r.provider_package,
            namespace_group: r.namespace_group,
            external_id: r.external_id,
            name: r.name,
            version: r.version,
        };
        record_provider_installation(&f.home, rec.clone()).unwrap();
        records.push(rec);
        let before = fs::read(&calls).unwrap();
        let run = Command::new(f.home.proxy_dir().join("snake"))
            .output()
            .unwrap();
        assert!(
            run.status.success(),
            "{}",
            String::from_utf8_lossy(&run.stderr)
        );
        assert_eq!(String::from_utf8(run.stdout).unwrap().trim(), v);
        assert_eq!(before, fs::read(&calls).unwrap());
    }
    assert!(matches!(
        unregister_provider_registries(&f.home, &f.reg, &f.key),
        Err(ProviderError::HasDependents { .. })
    ));
    for r in records.into_iter().rev() {
        let index = Index::load(&f.home).unwrap();
        let app = &index.installations[&r.installation_key];
        let root = app_root(app, &Storage::load(&f.home).unwrap()).unwrap();
        c.notify_uninstall(&r, &root).unwrap();
        uninstall(
            &context(&f.home),
            &r.installation_key,
            &RemoveRequest::default(),
        )
        .unwrap();
        remove_provider_installation_record(&f.home, &r.installation_key).unwrap();
    }
    assert_eq!(
        unregister_provider_registries(&f.home, &f.reg, &f.key).unwrap(),
        ["arcade"]
    );
}
#[test]
fn refusal_before_execution_and_bounded_transport() {
    let f = Fixture::new(true);
    assert!(matches!(
        BoundProviderClient::open(&f.home, &f.cfg, false),
        Err(ProviderError::Disabled { .. })
    ));
    let mut m = f.manifest.clone();
    m.package_provider[0].transport = vibe_core::manifest::ProviderTransportDecl::Http {
        url: "https://example.invalid".into(),
    };
    assert!(matches!(
        sync_installed_provider_registries(&f.home, &f.reg, &f.key, &m),
        Err(ProviderError::UnsupportedTransport { .. })
    ));
    let c = f.client();
    assert!(matches!(
        c.search("snake", 20, true),
        Err(ProviderError::Offline { .. })
    ));
    assert!(!f.runtime().exists());
    assert!(matches!(
        c.search("missing", 1, false),
        Err(ProviderError::NotFound { .. })
    ));
    for query in ["fail", "oversize", "stderr", "timeout"] {
        let e = c.search(query, 20, false).unwrap_err();
        assert!(matches!(e, ProviderError::Operational { .. }));
        assert!(!e.to_string().contains("SECRET"));
    }
    #[cfg(target_os = "linux")]
    assert!(
        !Path::new("/proc")
            .join(fs::read_to_string(f.runtime().join("pid")).unwrap())
            .exists()
    );
}
#[test]
fn reconcile_upgrade_preserves_opt_out_and_newer_owner() {
    use vibe_core::global_registry::mutate_registry_file_locked;
    let f = Fixture::new(false);
    mutate_registry_file_locked(&f.reg, |cfg| {
        cfg.registries[0].enabled = false;
        Ok(())
    })
    .unwrap();
    let mut m = f.manifest.clone();
    let mut retired = m.package_provider[0].clone();
    retired.id = "retired".into();
    retired.namespace_group = "io.retired".parse().unwrap();
    m.package_provider.push(retired);
    sync_installed_provider_registries(&f.home, &f.reg, &f.key, &m).unwrap();
    let root = f._dir.path().join("v2");
    fs::create_dir(&root).unwrap();
    let original = f._dir.path().join("package");
    fs::copy(original.join("provider.tgz"), root.join("provider.tgz")).unwrap();
    fs::write(
        root.join("vibe.toml"),
        fs::read_to_string(original.join("vibe.toml"))
            .unwrap()
            .replace("version='1.0.0'", "version='2.0.0'"),
    )
    .unwrap();
    let next = Manifest::read(root.join("vibe.toml")).unwrap();
    let pkg = from_manifest(
        next.clone(),
        root,
        PackageCoordinate {
            group: "org.fixture".into(),
            name: "store".into(),
            version: "2.0.0".into(),
        },
    )
    .unwrap();
    update(&context(&f.home), &pkg, &InstallRequest::default()).unwrap();
    sync_installed_provider_registries(&f.home, &f.reg, &pkg.package.key(), &next).unwrap();
    assert!(
        unregister_provider_registries(&f.home, &f.reg, &f.key)
            .unwrap()
            .is_empty()
    );
    let cfg = GlobalRegistryConfig::load_from(&f.reg).unwrap();
    assert_eq!(cfg.registries.len(), 1);
    assert_eq!(
        cfg.registries[0].provided_by.as_ref(),
        Some(&pkg.package.key())
    );
    assert!(!cfg.registries[0].enabled);
    fs::write(
        &f.reg,
        "[[registry]]\nname='arcade'\nurl='file:///manual'\n",
    )
    .unwrap();
    let before = fs::read(&f.reg).unwrap();
    assert!(
        sync_installed_provider_registries(&f.home, &f.reg, &pkg.package.key(), &next).is_err()
    );
    assert_eq!(before, fs::read(&f.reg).unwrap());
}
#[test]
fn stage_validates_identity_and_confines_files() {
    let f = Fixture::new(false);
    let c = f.client();
    let mut r = c
        .resolve(
            "symlink",
            None,
            detected_platform().unwrap(),
            detected_arch(),
            false,
        )
        .unwrap();
    assert!(
        c.stage_resolved_package(
            &r,
            detected_platform().unwrap(),
            detected_arch(),
            false,
            None
        )
        .is_err()
    );
    let before = fs::read(f.runtime().join("calls")).unwrap();
    r.commands[0].args = vec!["$app_root/../../escape".into()];
    assert!(
        c.stage_resolved_package(
            &r,
            detected_platform().unwrap(),
            detected_arch(),
            false,
            None
        )
        .is_err()
    );
    assert_eq!(before, fs::read(f.runtime().join("calls")).unwrap());
    assert!(!f.home.path().join("providers/sources").exists());
    assert!(
        c.resolve(
            "snake",
            Some(&"=2.0.0".parse().unwrap()),
            detected_platform().unwrap(),
            detected_arch(),
            false
        )
        .is_err()
    );
}
