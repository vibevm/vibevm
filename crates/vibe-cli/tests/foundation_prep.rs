specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-060#COMMAND-COVERAGE");

use vibe_mcp::tools::{McpTool, QueryPackageMcpTool, default_tools};
use vibe_test_support::UserScratch;

#[test]
fn extracted_dispatch_contract() {
    let scratch = UserScratch::new();
    for (argv, names) in [
        (&["--help"][..], &["doc"][..]),
        (&["doc", "--help"][..], &["build", "check", "manifest"][..]),
    ] {
        let result = scratch.vibe().args(argv).assert().success();
        let stdout = std::str::from_utf8(&result.get_output().stdout).expect("UTF-8 help");
        for name in names {
            assert!(
                stdout
                    .lines()
                    .any(|line| line.split_whitespace().next() == Some(*name)),
                "{argv:?} did not list {name}: {stdout}"
            );
        }
    }

    let public = QueryPackageMcpTool.descriptor();
    let mut matches = default_tools()
        .into_iter()
        .map(|tool| tool.descriptor())
        .filter(|descriptor| descriptor.name == "query_package");
    let registered = matches.next().expect("query_package is registered");
    assert_eq!(registered.name, public.name);
    assert_eq!(registered.input_schema, public.input_schema);
    assert_eq!(registered.description, public.description);
    assert!(
        matches.next().is_none(),
        "duplicate query_package registration"
    );

    assert!(
        include_str!("../src/command_progress/inventory.rs").contains("const TOP_LEVEL_COMMANDS:")
    );
    assert!(include_str!("../src/dispatch_doc.rs").contains("commands::doc::run("));
    assert!(
        include_str!("../../vibe-mcp/src/tools/query_package.rs")
            .contains("impl McpTool for QueryPackageMcpTool")
    );
}
