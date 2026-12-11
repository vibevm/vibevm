"""Read an installed verification capability; never dispatch its argv."""

import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess
import tomllib


# An exact template is necessary: e.g. 'cargo fix' is not a read-only test.
TEMPLATES = {
    "specmark": ["cargo", "test", "--locked", "--offline", "-p", "{package}", "{test}"],
    "//spec:": ["go", "test", "-mod=readonly", "-count=1", "-json", "{package}"],
    "@spec-jsdoc": ["node", "--test", "--test-reporter=tap", "{test_file}"],
}


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def document(path):
    with path.open("rb") as stream:
        return tomllib.load(stream)


def local(root, path):
    require(path.is_relative_to(root) and path.resolve() == path,
            "path escapes the consumer or crosses a symlink")
    return path


def release_hash(slot):
    # Installed release files, ordered by relative path components (sha256:).
    digest = hashlib.sha256()
    for path in sorted(slot.rglob("*"), key=lambda p: p.relative_to(slot).parts):
        require(not path.is_symlink(), "symbolic link in installed release")
        if path.is_dir() or path == slot / ".vibe-slot.toml":
            continue
        require(path.is_file(), "non-file entry in installed release")
        digest.update(path.relative_to(slot).as_posix().encode() + b"\0")
        digest.update(path.read_bytes() + b"\0")
    return "sha256:" + digest.hexdigest()


def inventory(*args):
    p = subprocess.run(["vibe", "--offline", *args, "--json"], capture_output=True, text=True)
    require(p.returncode == 0, p.stderr or p.stdout or f"inventory exited {p.returncode}")
    return json.loads(p.stdout)


def safe_targets(root, marker, targets):
    if marker == "specmark":
        return (len(targets) == 2 and re.fullmatch(r"[\w][\w-]*", targets[0], re.ASCII)
                and re.fullmatch(r"\w+(?:::\w+)*", targets[1], re.ASCII))
    if marker == "//spec:" and targets == ["."]:
        return True
    if len(targets) != 1 or not re.fullmatch(r"(?:\./)?[\w][\w./-]*", targets[0], re.ASCII):
        return False
    rel = Path(targets[0])
    if ".." in rel.parts or rel.is_absolute():
        return False
    path = local(root, root / rel)
    return path.is_dir() if marker == "//spec:" else path.is_file()


def discover(root, binding, report):
    if binding is None:
        return "not-configured", "no explicit binding"
    cfg = document(binding)
    require(type(cfg["schema"]) is int and cfg["schema"] == 1, "unsupported binding schema")
    rows = cfg.get("binding", [])
    require(isinstance(rows, list), "invalid binding list")
    if not rows:
        return "not-configured", "no explicit binding"
    providers = set()
    for row in rows:
        provider = row["provider"]
        require(re.fullmatch(r"[a-z0-9][a-z0-9.-]*/[a-z0-9][a-z0-9-]*", provider),
                "expected a full provider coordinate")
        require(provider not in providers, "duplicate provider binding")
        providers.add(provider)
        require(type(row["enabled"]) is bool and isinstance(row["target_args"], list)
                and all(isinstance(arg, str) for arg in row["target_args"]), "invalid binding")
    require(len(rows) == 1, "select one provider binding for this inspection")
    row = rows[0]
    provider = report["provider"] = row["provider"]
    group, name = provider.split("/")
    inventory("list", "--kind", "stack")["packages"]
    langs = inventory("list", "--kind", "lang")["packages"]
    inventory("extensions")["declarations"]
    if not row["enabled"]:
        return "skipped", "binding disabled"
    locked = [r for r in document(local(root, root / "vibe.lock"))["package"]
              if (r["kind"], r["group"], r["name"]) == ("lang", group, name)]
    require(len(locked) == 1, "no unique locked language provider")
    release = locked[0]
    require(sum(all(r[k] == release[k] for k in ("kind", "name", "version", "content_hash"))
                for r in langs) == 1, "language inventory does not identify locked release")
    version = release["version"]
    require(re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+(?:[-+][\w.+-]+)?", version), "invalid locked version")
    slot = local(root, root / "vibevm/vibedeps" / f"{group}.{name}" / version)
    require(release_hash(slot) == release["content_hash"], "installed content hash mismatch or unsupported recipe")
    manifest = document(slot / "vibe.toml")["package"]
    require(all(manifest[k] == release[k] for k in ("kind", "group", "name", "version")),
            "installed manifest identity mismatch")
    path = slot / "verify-capability.toml"
    if not path.exists():
        return "not-configured", "verified release has no descriptor"
    cap = document(path)
    require(type(cap["schema"]) is int and cap["schema"] == 1 and cap["provider"] == provider
            and cap["version"] == version, "descriptor identity mismatch")
    verify = cap["verify"]
    marker = cap["marker_syntax"]
    require(verify["read_only"] is True and verify["working_dir"] == "."
            and verify["evidence_kind"] == "nonzero-test-run" and marker in TEMPLATES
            and verify["command"] == TEMPLATES[marker], "unsafe or unknown verification descriptor")
    require(safe_targets(root, marker, row["target_args"]), "invalid verification target")
    return "selected", f"matched locked release {version} and read-only descriptor"


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binding", type=Path, nargs="?")
    args = parser.parse_args()
    result = {"provider": None}
    try:
        state, reason = discover(Path.cwd(), args.binding, result)
    except (OSError, ValueError, TypeError, KeyError, RuntimeError) as error:
        state, reason = "blocked", str(error)
    print(json.dumps({**result, "disposition": state, "reason": reason}))
