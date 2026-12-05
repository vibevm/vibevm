# Explicit local Markdown audit (A-09)

Only on request, take the bound project root and its project-relative `00-start-here.md` and Markdown documents under the bound `context/` directory. Do not discover private documents or follow directory aliases. Invoke the packaged [checker](../scripts/link_lint.py) with `PYTHONDONTWRITEBYTECODE=1 python3 SCRIPT ROOT SOURCE [SOURCE ...]`; pass paths as separate arguments. The checker reads UTF-8 Markdown and checks local file destinations in inline links/images and reference definitions. Relative paths start at the source’s directory. Web links and fragment-only links are skipped, not reported as validated.

Exit 0 means no local file findings for the supplied sources, not remote availability or anchor correctness. Exit 1 reports `source:line: reason` for broken, unsafe or unreadable inputs. Preserve the diagnostics without rewriting the documents or following a link outside the root.
