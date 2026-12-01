use vibe_doc::surface::commands::tree_from;

const ROOT: &str = "Do things.\n\nUsage: vibe [OPTIONS] <COMMAND>\n\nCommands:\n  build  Render a package\n  help   Print this message\n\nOptions:\n      --json  Machine output\n  -h, --help  Print help\n";
const BUILD: &str = "Render a package.\n\nUsage: vibe build [OPTIONS]\n\nOptions:\n      --format <FORMAT>  Which projection\n  -h, --help             Print help\n";

fn screen(path: &[String]) -> Result<String, String> {
    match path {
        [] => Ok(ROOT.to_owned()),
        [command] if command == "build" => Ok(BUILD.to_owned()),
        _ => Err(format!("unexpected path {path:?}")),
    }
}

#[test]
fn tree_from_walks_supplied_help_screens() {
    let result = tree_from("vibe", &mut screen).unwrap();
    let paths: Vec<_> = result.iter().map(|command| command.path.as_str()).collect();
    assert_eq!(paths, ["vibe", "vibe build"]);
    assert_eq!(result[0].flags[0].name, "--json");
    assert_eq!(result[1].summary, "Render a package");
    assert_eq!(result[1].flags[0].name, "--format");
    assert_eq!(result[1].flags[0].value, "FORMAT");
}

#[test]
fn tree_from_names_the_command_whose_help_failed() {
    let error = tree_from("vibe", &mut |path| match path {
        [command] if command == "build" => Err("boom".to_owned()),
        _ => screen(path),
    })
    .unwrap_err();
    assert!(
        error.to_string().contains("`vibe build --help`: boom"),
        "{error}"
    );
}
