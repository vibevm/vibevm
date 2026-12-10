specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-NEW-COMMAND");

mod compose;
mod fmt;
mod new;
use crate::cli::{SpecArgs, SpecSubcommand};
use crate::output::Context;

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-NEW-COMMAND")]
pub(crate) fn run(ctx: &Context, args: SpecArgs) -> anyhow::Result<Option<u8>> {
    match args.command {
        SpecSubcommand::New(mut args) => {
            args.path = super::stealth_select::spec_root(&args.path, &args.target_pair)?;
            new::run(ctx, &args)
        }
        SpecSubcommand::Fmt(mut args) => {
            args.path = super::stealth_select::spec_root(&args.path, &args.target_pair)?;
            fmt::run(ctx, args)
        }
        SpecSubcommand::Compose(args) => compose::run(ctx, args),
    }
}

#[allow(dead_code)]
#[allow(
    clippy::result_large_err,
    reason = "admission returns the shared command diagnostic directly"
)]
pub(super) mod target;

#[cfg(test)]
mod tests {
    use super::target::admit;
    use specmark::spec;
    use std::{fs, path::Path};
    use vibe_dialect::diagnostic::{TARGET_EXISTS, UNSUPPORTED_CONSTRUCT};

    const MANIFEST: &str = "[project]\ngroup='local.demo'\nname='demo'\nversion='1.0.0'\n";
    const SPECS: &str = "vibevm/vibespecs";
    const PROPOSED: &str = "common/PROP-017-newer.xml";
    pub(super) fn root() -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        fs::write(root.path().join("vibe.toml"), MANIFEST).unwrap();
        root
    }
    fn refused(root: &Path, path: &str, create: bool, code: &str) {
        let d = admit(root, path, create).unwrap_err();
        assert_eq!(d.code, code, "{path}: {}", d.message);
        assert_eq!(
            d.fix.as_deref(),
            Some("use an unoccupied editable native spec path")
        );
    }
    #[test]
    #[spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-NEW-CREATE-ONLY")]
    fn foundation_spec_admission_legacy() {
        let r = root();
        let p = r.path();
        let t = admit(&p.join("."), PROPOSED, true).unwrap();
        assert_eq!(t.address, "spec://local.demo/demo/common/PROP-017");
        assert_eq!(t.source, format!("{SPECS}/{PROPOSED}"));
        assert!(!p.join("vibevm").exists());
        let dir = p.join(SPECS).join("common");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("PROP-017-older.md"), "original").unwrap();
        for path in [
            PROPOSED,
            "common/PROP-017-older.xml",
            "common/PROP-017-older.md",
        ] {
            refused(p, path, true, TARGET_EXISTS);
        }
        admit(p, "common/PROP-017-older.md", false).unwrap();
        refused(p, PROPOSED, false, UNSUPPORTED_CONSTRUCT);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        assert_eq!(
            fs::read(dir.join("PROP-017-older.md")).unwrap(),
            b"original"
        );
    }
    #[test]
    #[spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-NEW-COMMAND")]
    fn foundation_spec_admission_policy_and_paths() {
        let r = root();
        let p = r.path();
        for path in [
            "",
            "/a.md",
            "./a.md",
            "a//b.md",
            "../b.xml",
            "C:/a.xml",
            "a\\b.md",
            "con.xml",
            "a#.md",
            "a.MD",
            "derived/a.xml",
            "changes/x/a.md",
            "boot/STATIC.xml",
        ] {
            refused(p, path, true, UNSUPPORTED_CONSTRUCT);
        }
        fs::write(p.join("vibe.toml"), format!("{MANIFEST}sources=[]\n")).unwrap();
        refused(p, PROPOSED, true, UNSUPPORTED_CONSTRUCT);
        let row = |file: &str| {
            format!(
                "\n[[project.sources]]\nfile='{file}'\nmedia='application/xml'\ninterpretation='vibe-spec'\nrole='spec'\nloading='explicit'\n"
            )
        };
        let manifest = format!("{MANIFEST}{}", row(&format!("{SPECS}/{PROPOSED}")));
        fs::write(p.join("vibe.toml"), &manifest).unwrap();
        admit(p, PROPOSED, true).unwrap();
        refused(p, "unknown.xml", true, UNSUPPORTED_CONSTRUCT);
        fs::create_dir(p.join("common")).unwrap();
        fs::write(p.join("common/PROP-017-old.xml"), "outside").unwrap();
        admit(p, PROPOSED, true).unwrap(); // not declared
        fs::write(
            p.join("vibe.toml"),
            format!("{manifest}{}", row("common/PROP-017-old.xml")),
        )
        .unwrap();
        refused(p, PROPOSED, true, TARGET_EXISTS);
        assert!(!p.join("vibevm").exists());
    }
    #[cfg(unix)]
    #[test]
    #[spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-NEW-COMMAND")]
    fn foundation_spec_admission_links() {
        use std::os::unix::fs::symlink;
        let r = root();
        let p = r.path();
        let storage = p.join("storage");
        fs::create_dir(&storage).unwrap();
        for part in [
            SPECS,
            "vibevm/vibespecs/common",
            "vibevm/vibespecs/common/PROP-017-newer.xml",
        ] {
            let link = p.join(part);
            fs::create_dir_all(link.parent().unwrap()).unwrap();
            symlink(&storage, &link).unwrap();
            refused(p, PROPOSED, true, UNSUPPORTED_CONSTRUCT);
            refused(p, PROPOSED, false, UNSUPPORTED_CONSTRUCT);
            fs::remove_file(link).unwrap();
        }
        assert_eq!(fs::read_dir(storage).unwrap().count(), 0);
    }
    #[cfg(unix)]
    #[test]
    #[spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-NEW-COMMAND")]
    fn foundation_spec_admission_linked_project_and_ancestor() {
        use std::os::unix::fs::symlink;
        let r = root();
        let p = r.path();
        let member = p.join("members/demo");
        fs::create_dir_all(&member).unwrap();
        fs::write(
            p.join("vibe.toml"),
            "[workspace]\nmembers=['members/demo']\n",
        )
        .unwrap();
        fs::write(member.join("vibe.toml"), MANIFEST).unwrap();
        admit(&member, PROPOSED, true).unwrap();
        symlink(&member, p.join("alias")).unwrap();
        symlink(p.join("members"), p.join("redirect")).unwrap();
        for path in ["alias", "redirect/demo"] {
            refused(&p.join(path), PROPOSED, true, UNSUPPORTED_CONSTRUCT);
        }
        assert!(!member.join("vibevm").exists());
    }
}
