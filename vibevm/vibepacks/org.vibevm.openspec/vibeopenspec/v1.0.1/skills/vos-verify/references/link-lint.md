# Explicit local Markdown audit (A-09)

Only on request, take the bound project root and its project-relative `00-start-here.md` and Markdown documents under the bound `context/` directory. Do not discover private documents or follow directory aliases. Invoke the packaged [checker](../scripts/link_lint.py) with `PYTHONDONTWRITEBYTECODE=1 python3 SCRIPT [FLAGS] ROOT SOURCE [SOURCE ...]`; pass paths as separate arguments. The checker reads UTF-8 Markdown and checks local file destinations in inline links/images and reference definitions. Relative paths start at the source’s directory. By default (no flags), web links and fragment-only links are skipped, not reported as validated.

Optional read-only flags (placed before `ROOT`):

- `--anchors`: verify local `#fragment` anchors (including same-file `#fragment`) against target Markdown ATX headings using GitHub-style slug normalization (ignoring YAML frontmatter, HTML comments and code fences). Missing anchors report `source:line: missing anchor '#frag' in target`.
- `--task-refs`: scan completed task items (`- [x]` / `* [X]` outside code fences) for backticked repo-relative file paths and verify each exists as a regular file inside `ROOT` without following links. Missing or unsafe paths report `source:line: phantom completion: reason`.
- `--reality-drift`: compare `vibevm/vibedeps/...` references against `<ROOT>/vibe.lock` (when present) and verify `vibevm/vibedeps/...` and `vibevm/vibepacks/...` paths exist via no-follow `lstat`, ignoring code fences and `PROP-085` neighbour blocks (`<!-- SPECKIT START -->`..`<!-- SPECKIT END -->`, `<!-- OPENSPEC:START -->`..`<!-- OPENSPEC:END -->`). Findings report `source:line: reality drift: reason`.

Exit 0 means no findings for the enabled checks on the supplied sources, not remote availability or unrequested gates. Exit 1 reports `source:line: reason` for broken, unsafe or unreadable inputs. Preserve the diagnostics without rewriting the documents or following a link outside the root.
