"""Locate the frontier's plan and perimeter root without publishing a view."""

from pathlib import Path
import runpy


STEWARD = Path(__file__).resolve().parents[2] / "steward-common/scripts/steward_home.py"


def resolved_inputs(home: Path | None) -> tuple[Path, Path]:
    steward = runpy.run_path(str(STEWARD))
    cwd = Path.cwd()
    repository = steward["Repository"](cwd)
    match = steward["resolve"](steward["steward_home"](home), cwd, repository=repository)
    if match.status == "ambiguous":
        raise steward["StewardError"]("CONTEXT_AMBIGUOUS", "multiple contexts match this checkout")
    if match.status != "found":
        raise steward["StewardError"]("CONTEXT_NOT_FOUND", "no context matches this checkout")
    return match.context_dir / "plan.toml", Path(repository.worktree_root)
