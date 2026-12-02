specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-087#REPLAY-MECHANICS");
use super::{tests::git, *};
use crate::change::{
    DocumentForm,
    documents_cases::{load, project},
};
use std::{fs, path::Path};

const TARGET: &str = r#"[project]
group="org.fixture"
name="alpha"
version="1.0.0"
[[project.sources]]
file="spec/DOC.xml"
media="application/xml"
interpretation="vibe-spec"
role="spec"
loading="explicit"
[[project.sources]]
directory="vibevm/vibespecs/common"
media="text/markdown"
interpretation="vibe-spec"
role="spec"
loading="scan"
[[project.sources]]
directory="imports"
media="text/markdown"
interpretation="dialect"
role="spec"
loading="scan"
dialect="openspec"
edition="2.2"
mount="openspec"
"#;
const XML: &str =
    r#"<spec xmlns="https://vibevm.org/spec/1"><R title="R" kind="req"><p>target</p></R></spec>"#;
const ADDR: &str = "spec://org.fixture/alpha/DOC#R";
fn write(root: &Path, path: &str, text: &str) {
    let p = root.join(path);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
}
fn commit(root: &Path) -> GitTree {
    git(root, &["add", "."]);
    git(
        root,
        &["-c", "commit.gpgsign=false", "commit", "-qm", "snapshot"],
    );
    GitTree::freeze(root, "HEAD").unwrap()
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#REPLAY-MECHANICS")]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#REPLAY-READS-ONLY")]
fn replay_layout_uses_target_sources_and_no_checkout_fallback() {
    let delta = format!("schema=1\n[[operation]]\nid='op-1'\nclass='remove'\ntarget='{ADDR}'\n");
    let (mut model, _) = load(&project(&delta, &[], XML));
    model.operations[0].parent = Some("spec://org.fixture/alpha/common/ABSENT#P".into());
    assert_eq!(
        format!(
            "{}R",
            vibe_facts::address_prefix("org.fixture/alpha", "spec/DOC.xml").unwrap()
        ),
        ADDR
    );
    for (prefix, node) in [("", "."), ("nested", "groups/g/apps/a")] {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path();
        git(repo, &["init", "-q"]);
        git(repo, &["config", "user.name", "Fixture"]);
        git(repo, &["config", "user.email", "fixture@example.invalid"]);
        let ws = repo.join(prefix);
        let selected = ws.join(node);
        let middle = ws.join("groups/g");
        let default = TARGET.split("[[project.sources]]").next().unwrap();
        let members = |p: &str| format!("{default}[workspace]\nmembers=['{p}']\n");
        if node != "." {
            write(&ws, "vibe.toml", &members("groups/*"));
            write(&middle, "vibe.toml", &members("apps/*"));
            write(&middle, "apps/b/vibe.toml", default);
            write(&ws, "groups/nonmember/content", "no manifest");
        }
        write(&selected, "vibe.toml", TARGET);
        write(&selected, "spec/DOC.xml", XML);
        let tree = commit(repo);
        write(&selected, "vibe.toml", default);
        write(
            &selected,
            "vibevm/vibespecs/DOC.xml",
            &XML.replace("target", "checkout"),
        );
        write(
            &selected,
            "vibevm/vibespecs/common/ABSENT.md",
            "# Checkout\n",
        );
        if node != "." {
            write(&middle, "vibe.toml", &members("apps/b"));
        }
        let result = baseline(&tree, prefix, node, &model).unwrap();
        let doc = result.docs.get("DOC").unwrap();
        assert_eq!(doc.path, "spec/DOC.xml");
        assert_eq!(doc.form, DocumentForm::Xml);
        assert_eq!(doc.bytes, XML.as_bytes());
        assert_eq!(doc.doc, vibe_specdoc::from_xml(XML).unwrap());
        assert!(result.docs.live_unit(ADDR).is_some());
        assert!(result.docs.get("common/ABSENT").is_none());
        assert_eq!(result.docs.mounts, [("openspec".into(), "imports".into())]);
        let pre = if node == "." {
            String::new()
        } else {
            format!("{prefix}/{node}/")
        };
        assert_eq!(
            result.candidates["common/ABSENT"],
            [
                format!("{pre}vibevm/vibespecs/common/ABSENT.md"),
                format!("{pre}vibevm/vibespecs/common/ABSENT.xml")
            ]
        );
        if node != "." {
            let excluded = commit(repo);
            write(&middle, "vibe.toml", &members("apps/*"));
            assert!(baseline(&excluded, prefix, node, &model).is_err());
        }
        write(&selected, "vibe.toml", &members("missing"));
        assert!(baseline(&commit(repo), prefix, node, &model).is_err());
        write(&selected, "vibe.toml", &default.replace("alpha", "other"));
        assert!(baseline(&commit(repo), prefix, node, &model).is_err());
    }
}
