use std::path::Path;

#[test]
fn release_workflow_forwards_replace_published_to_prepare() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../.github/workflows/release-distributions.yml");
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
        .replace("\r\n", "\n");
    let input = concat!(
        "      replace_published:\n",
        "        description: Let prepare delete and replace an already published release of this version\n",
        "        required: true\n",
        "        type: boolean\n",
        "        default: false\n",
    );
    assert!(text.contains(input), "replace_published input is missing");
    assert!(
        text.contains("          VIBEVM_DIST_REPLACE_PUBLISHED: ${{ inputs.replace_published }}\n")
    );
    assert!(text.contains(
        "          if [ \"$VIBEVM_DIST_REPLACE_PUBLISHED\" = true ]; then set -- \"$@\" --replace-published; fi\n"
    ));
    assert!(text.contains("          target/debug/xtask dist prepare \"$@\"\n"));
}
