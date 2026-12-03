"""Seed one local, unanswered change; snapshot reads never modify the project."""
from pathlib import Path
import sys

ID = "chg-0123456789abcdef0123456789abcdef"
SPECS = Path("vibevm/vibespecs")
CHANGE = SPECS / "changes" / ID


if __name__ == "__main__":
    root = Path(sys.argv[1])
    assert not any(root.iterdir())
    (root / "vibe.toml").write_text('[project]\ngroup="org.demo"\nname="eval"\nversion="1.0.0"\n')
    folder = root / CHANGE
    folder.mkdir(parents=True)
    (folder / "change.toml").write_text(f'schema=1\norigins=[]\n[change]\nid="{ID}"\n'
        'selected_node="."\nslug="timeout"\ntitle="Timeout"\n'
        '[[documents]]\nrole="intent"\npath="intent.md"\nnormative=true\ninput=true\n'
        '[[documents]]\nrole="acceptance"\npath="acceptance.md"\nnormative=true\ninput=true\n')
    (folder / "acceptance.md").write_text("# Acceptance\n")
    (folder / "intent.md").write_text("Enforce a timeout measured in seconds.\n")
