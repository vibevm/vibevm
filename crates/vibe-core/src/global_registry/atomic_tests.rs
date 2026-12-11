specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-097#REGISTRY-PROVIDED-BY-PROVENANCE");
use super::{GlobalRegistryConfig, GlobalRegistryError, mutate_registry_file_locked};
use crate::manifest::{RegistrySection, RegistryType};
use std::{fs, sync::Barrier, thread};

const PROVIDER: &str = "[[registry]]\nname='store'\ntype='provider'\nprovider_id='arcade'\nnamespace_group='org.arcade'\nprovider_package='org.example/store@1.2.3'\nprovided_by='org.example/store@1.2.3'\n";
#[test]
fn provenance_and_provider_round_trip_without_url() {
    let input = format!(
        "# local preferences\n{PROVIDER}\n[[registry]]\nname='work'\nurl='file:///work'\nprovided_by='org.work/source@0.1.0'\n"
    );
    let mut cfg: GlobalRegistryConfig = toml::from_str(&input).unwrap();
    assert!(!RegistryType::Provider.is_git());
    cfg.registries[0].enabled = false;
    let text = crate::toml_preserve::render_preserving(Some(&input), &cfg).unwrap();
    assert!(text.contains("# local preferences"));
    assert!(!text.split("[[registry]]").nth(1).unwrap().contains("url"));
    let read: GlobalRegistryConfig = toml::from_str(&text).unwrap();
    assert_eq!(cfg.registries, read.registries);
    for wrong in [
        "org.example/store",
        "org.example/store@^1.0.0",
        "app:org.example/store@1.2.3",
        "org.example/store@latest",
        " org.example/store@1.2.3",
    ] {
        assert!(
            toml::from_str::<GlobalRegistryConfig>(&input.replace(
                "provided_by='org.example/store@1.2.3'",
                &format!("provided_by='{wrong}'")
            ))
            .is_err()
        );
        assert!(
            toml::from_str::<GlobalRegistryConfig>(&input.replace(
                "provider_package='org.example/store@1.2.3'",
                &format!("provider_package='{wrong}'")
            ))
            .is_err()
        );
    }
    for wrong in [
        PROVIDER.replace("type='provider'", "type='git'"),
        PROVIDER.to_owned() + "url='file:///fake'\n",
        PROVIDER.replace("provider_id='arcade'", "depth=5"),
        PROVIDER.to_owned() + "key_ref='should-not-be-here'\n",
    ] {
        assert!(toml::from_str::<GlobalRegistryConfig>(&wrong).is_err());
    }
}
#[test]
fn concurrent_writers_preserve_every_edit_and_publish_only_complete_files() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nested/registry.toml");
    mutate_registry_file_locked(&path, |_| Ok(())).unwrap();
    let start = Barrier::new(9);
    thread::scope(|s| {
        for i in 0..8 {
            let path = &path;
            let start = &start;
            s.spawn(move || {
                start.wait();
                mutate_registry_file_locked(path, |cfg| {
                    let n = cfg.registries.len();
                    thread::yield_now();
                    cfg.registries
                        .push(RegistrySection::new(format!("r{i}"), "file:///dir"));
                    Ok(n)
                })
                .unwrap()
            });
        }
        start.wait();
        for _ in 0..150 {
            let text = fs::read_to_string(&path).unwrap();
            let _: GlobalRegistryConfig = toml::from_str(&text).unwrap();
        }
    });
    assert_eq!(
        GlobalRegistryConfig::load_from(&path)
            .unwrap()
            .registries
            .len(),
        8
    );
    assert!(path.with_extension("toml.lock").exists());
}
#[test]
fn invalid_input_and_rejected_mutation_preserve_original_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("registry.toml");
    fs::write(&path, PROVIDER).unwrap();
    assert!(
        mutate_registry_file_locked(&path, |cfg| {
            cfg.registries.clear();
            Err::<(), _>(GlobalRegistryError::Io {
                path: path.clone(),
                source: std::io::Error::other("abort"),
            })
        })
        .is_err()
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), PROVIDER);
    fs::write(&path, "[bad!").unwrap();
    assert!(
        mutate_registry_file_locked(&path, |_| -> Result<(), _> {
            panic!("malformed config reached callback")
        })
        .is_err()
    );
    assert_eq!(fs::read_to_string(path).unwrap(), "[bad!");
}
