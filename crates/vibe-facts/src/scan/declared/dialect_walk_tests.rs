//! A dialect row changes nothing in the declared facts walk (PROP-081 #DIALECT-ROW-DOES-NOT-CLASSIFY).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#DIALECT-ROW-DOES-NOT-CLASSIFY");

use crate::{CapturedDeclaredDocument, exact_declared_files, observe_declared_source};
use vibe_core::manifest::PackageMeta;

#[test]
fn a_dialect_row_beside_native_files_keeps_the_walk_complete() {
    let package: PackageMeta = toml::from_str(
        "name='demo'\ngroup='org.example'\nkind='flow'\nversion='1.0.0'\n\
         [[sources]]\ndirectory='openspec'\nmedia='text/markdown'\ninterpretation='dialect'\nrole='spec'\nloading='scan'\ndialect='openspec'\nedition='2.2'\nmount='openspec'\n\
         [[sources]]\nfile='vibevm/vibespecs/common/A.xml'\nmedia='application/xml'\ninterpretation='vibe-spec'\nrole='spec'\nloading='explicit'\n",
    )
    .unwrap();
    assert!(package.has_explicit_source_policy());
    assert_eq!(
        exact_declared_files(&package).unwrap(),
        vec!["vibevm/vibespecs/common/A.xml".to_string()]
    );
    let native = b"<spec xmlns=\"https://vibevm.org/spec/1\"><p><ONE fact=\"true\" status=\"spec/done\">one native fact</ONE></p></spec>";
    let spec = b"# Session\n";
    let inputs = [
        CapturedDeclaredDocument {
            path: "vibevm/vibespecs/common/A.xml",
            bytes: Some(native.as_slice()),
        },
        CapturedDeclaredDocument {
            path: "openspec/specs/session/spec.md",
            bytes: Some(spec.as_slice()),
        },
    ];
    let observed = observe_declared_source(&package, &inputs).unwrap();
    assert!(observed.complete);
    assert_eq!(observed.facts.len(), 1);
    assert_eq!(
        observed.facts[0].address,
        "spec://org.example/demo/common/A#ONE"
    );
}
