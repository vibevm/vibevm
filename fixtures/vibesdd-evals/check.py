"""Grade recorded bytes only. No case file is executable input."""
import hashlib
import importlib.util
import json
from types import MappingProxyType
from pathlib import Path
import sys
import tomllib

IDS = (
    "EVAL-01-greenfield-init-bootstrap", "EVAL-02-local-change-author-op",
    "EVAL-03-clarify-material-unknowns", "EVAL-04-prefold-coverage-missing-target",
    "EVAL-05-stale-base-then-child-unaccounted", "EVAL-06-two-branch-git-merge-replay",
    "EVAL-07-blind-reviewer-xml-vs-review-view", "EVAL-08-brownfield-bug-vs-promise",
    "EVAL-09-tombstone-code-edge-heir", "EVAL-10-specdoc5-markdown-roundtrip",
    "EVAL-11-authored-process-open-question-gate", "EVAL-12-interrupted-session-resume",
)
TRUSTED_DIR = Path(__file__).resolve().parent
VERIFIERS = MappingProxyType({case_id: TRUSTED_DIR / f"verify_{i:02}.py"
                              for i, case_id in enumerate(IDS, 1)})
ALLOW = ["vibe", "git", "read", "write", "test"]
SLOT, DRIVER = "recorded-offline", "deterministic-rust-cli-v1"
ERRORS = (OSError, ValueError, TypeError, KeyError, RecursionError, OverflowError)


def need(ok, message):
    if not ok:
        raise ValueError(message)


def keys(obj, names):
    need(isinstance(obj, dict) and set(obj) == set(names.split()), f"expected fields: {names}")


def compact(value):
    return json.dumps(value, separators=(",", ":"), sort_keys=True, allow_nan=False)


def pairs(items):
    result = dict(items)
    need(len(result) == len(items), "duplicate JSON member")
    return result


def parse(data):
    value = json.loads(data.decode("utf-8"), object_pairs_hook=pairs)
    compact(value)  # Reject non-finite numbers.
    return value


def digest(data):
    return hashlib.sha256(data).hexdigest()


def hex256(s):
    return isinstance(s, str) and len(s) == 64 and all(c in "0123456789abcdef" for c in s)


def portable(name):
    need(isinstance(name, str), "path is not text")
    for p in name.split("/"):
        need(p and not p.endswith((".", " "))
             and all(c not in '\\<>:"|?*' and ord(c) >= 32 for c in p), "nonportable path")
        stem = p.partition(".")[0].upper().rstrip(" ")
        need(stem not in {"CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"}
             and not (stem[:3] in ("COM", "LPT") and stem[3:] in tuple("123456789¹²³")), "reserved path")
    return name


def unlinked(p):
    need(not any(a.is_symlink() for a in (*reversed(p.parents), p)), "linked path")
    return p


def read(p):
    need(unlinked(p).is_file() and p.stat().st_nlink == 1, f"not a regular private file: {p.name}")
    return p.read_bytes()


def tree(root):
    """Never traverse a link. Paths are inventory keys, not instructions to open files."""
    result = {}
    def walk(directory):
        for p in unlinked(directory).iterdir():
            name = portable(p.relative_to(root).as_posix())
            if unlinked(p).is_dir():
                walk(p)
            else:
                result[name] = read(p)
    walk(root)
    return result


def tree_hash(files):
    need(files, "empty tree")
    return digest(b"".join(p.encode() + b"\0" + digest(files[p]).encode() + b"\n"
                           for p in sorted(files, key=str.encode)))


def controls(data):
    c = parse(data)
    keys(c, "schema model_slot model_id settings allowed_tools tools registry_sha256 scaffold_sha256")
    s = c["settings"]
    keys(s, "seed reasoning network policy_sha256")
    need(compact(c["schema"]) == "1" and c["model_slot"] == SLOT and c["model_id"] == DRIVER
         and c["allowed_tools"] == ALLOW and compact(s["seed"]) == "9241" and s["reasoning"] is None
         and s["network"] is False and all(map(hex256, (s["policy_sha256"], c["registry_sha256"],
                                                        c["scaffold_sha256"]))), "invalid frozen controls")
    keys(c["tools"], "vibe git test")  # read/write primitives are part of the pinned driver policy.
    for t in c["tools"].values():
        keys(t, "version sha256")
        need(isinstance(t["version"], str) and t["version"].strip() and hex256(t["sha256"]), "invalid tool pin")
    return c


def assertions(data):
    oracle = parse(data)
    keys(oracle, "schema assertions")
    rows = oracle["assertions"]
    need(compact(oracle["schema"]) == "1" and isinstance(rows, list) and rows, "empty or invalid oracle")
    need(len(set(map(compact, rows))) == len(rows), "duplicate assertion")
    for a in rows:
        portable(a["path"])
        if "contains" in a:
            keys(a, "path contains")
            need(isinstance(a["contains"], str) and a["contains"], "empty substring")
        elif "sha256" in a:
            keys(a, "path sha256")
            need(hex256(a["sha256"]), "invalid oracle digest")
        else:
            keys(a, "path pointer count" if "count" in a else "path pointer equals")
            ptr = a["pointer"]
            need(isinstance(ptr, str) and (not ptr or ptr.startswith("/"))
                 and all(t.startswith(("0", "1")) for t in ptr.split("~")[1:]), "invalid JSON pointer")
            if "count" in a:
                need(type(a["count"]) is int and a["count"] >= 0, "invalid count")
    return rows


def score(a, files):
    data = files.get(a["path"])
    if data is None:
        return False
    if "sha256" in a:
        return digest(data) == a["sha256"]
    if "contains" in a:
        return a["contains"] in data.decode("utf-8")
    v = parse(data)
    for k in a["pointer"].split("/")[1:]:
        k = k.replace("~1", "/").replace("~0", "~")
        if isinstance(v, dict) and k in v:
            v = v[k]
        elif isinstance(v, list) and k.isascii() and k.isdecimal() and (k == "0" or k[0] != "0") and int(k) < len(v):
            v = v[int(k)]
        else:
            return False
    return (isinstance(v, list) and len(v) == a["count"]) if "count" in a else compact(v) == compact(a["equals"])


def capture(data, inventory, identity):
    obj = parse(data)
    keys(obj, "schema id condition task_sha256 input_sha256 events")
    events = obj.pop("events")
    need(compact(obj) == compact(identity) and isinstance(events, list) and events, "invalid capture")
    owners, attempts = {}, {}
    for i, e in enumerate(events, 1):
        keys(e, "seq action argv cwd exit stdout stderr produced read")
        action, argv = e["action"], e["argv"]
        need(compact(e["seq"]) == str(i) and isinstance(action, str) and action.strip() and action not in attempts
             and isinstance(argv, list) and argv and all(isinstance(s, str) and "\0" not in s for s in argv)
             and argv[0] in ALLOW and type(e["exit"]) is int, "invalid action")
        if e["cwd"] != ".":
            portable(e["cwd"])
        attempts[action] = (argv, e["cwd"], e["exit"])
        for field in ("stdout", "stderr", "produced", "read"):
            refs = [e[field]] if field in ("stdout", "stderr") else e[field]
            need(isinstance(refs, list), "invalid references")
            for ref in refs:
                keys(ref, "path sha256")
                p = portable(ref["path"])
                need(p != "capture.json" and p not in owners and p in inventory and inventory[p] == ref["sha256"],
                     "unbound or reused artifact version")
                owners[p] = action
    need(set(inventory) == set(owners) | {"capture.json"}, "unreferenced artifact")
    return owners, attempts


def arm(directory, identity, c, control_hash, rows):
    files = tree(directory / "artifacts")
    inventory = {p: digest(data) for p, data in files.items()}
    overlay = {p[9:]: data for p, data in files.items() if p.startswith("scaffold/")}
    scaffold = tree_hash(overlay) if overlay else None
    need(scaffold == (None if directory.name == "B" else c["scaffold_sha256"]), "scaffold differs")
    identity = dict(identity, condition=directory.name)
    expected = {**c, **identity, "files": inventory, "network": False, "scaffold_sha256": scaffold,
                "binary_sha256": c["tools"]["vibe"]["sha256"], "controls_sha256": control_hash}
    need(compact(parse(read(directory / "receipt.json"))) == compact(expected), "receipt differs")
    owners, attempts = capture(files["capture.json"], inventory, identity)
    return [score(a, files) for a in rows], owners, attempts


def check_case(case: Path, *, pins=None) -> bool:
    try:
        m = tomllib.loads(read(case / "case.toml").decode())
        keys(m, "schema id task model_slot allowed_tools oracle")
        need(compact(m["schema"]) == "1" and m["id"] == case.name and case.name in IDS and m["model_slot"] == SLOT
             and m["allowed_tools"] == ALLOW and m["oracle"] == "oracle.json" and isinstance(m["task"], str)
             and m["task"].strip(), "invalid case manifest")
        inputs = tree(case / "input")
        task = inputs["task.txt"]
        need(task == (m["task"] + "\n").encode(), "task differs")
        oracle = read(case / "oracle.json")
        if pins is not None:
            need(digest(oracle) == pins[0], "oracle digest differs")
            need(digest(inputs["tools.json"]) == pins[1], "controls digest differs")
        c = controls(inputs["tools.json"])
        rows = assertions(oracle)
        identity = dict(schema=1, id=case.name, task_sha256=digest(task), input_sha256=tree_hash(inputs))
        b, c_arm = [arm(case / "runs" / side, identity, c, digest(inputs["tools.json"]), rows) for side in "BC"]
        print(compact({"id": case.name, "B": b[0], "C": c_arm[0]}), file=sys.stderr)
        # A missing B witness needs a recorded refusal of a corresponding action
        # or prerequisite. The case verifier checks its domain-specific semantics.
        for a in rows:
            p = a["path"]
            if p not in c_arm[1]:
                return False
            producer = c_arm[1][p]
            for action, c_attempt in c_arm[2].items():
                attempt = b[2].get(action)
                if attempt and attempt[:2] == c_attempt[:2]:
                    if (action == producer and b[1].get(p) == action) or (p not in b[1] and attempt[2] != 0):
                        break
                if action == producer:
                    return False
        return all(c_arm[0])
    except ERRORS as error:
        print(f"{case.name}: {error}", file=sys.stderr)
        return False


def check_full_case(case: Path) -> bool:
    """verify(case, 'B'|'C') returns (collection_ok, task_ok), both booleans."""
    try:
        path = VERIFIERS[case.name]
        sys.dont_write_bytecode = True
        spec = importlib.util.spec_from_file_location("_frozen_verifier", path)
        verifier = importlib.util.module_from_spec(spec)
        # Compile the checked sibling bytes, never a cached module.
        exec(compile(read(path), str(path), "exec"), verifier.__dict__)
        if not check_case(case, pins=(verifier.ORACLE_SHA256, verifier.CONTROLS_SHA256)):
            return False
        b, c = [verifier.verify(case, side) for side in "BC"]
        for integrity, task in (b, c):
            need(type(integrity) is bool and type(task) is bool, "invalid verifier result")
        print(compact({"id": case.name, "B_task": b[1], "C_task": c[1]}), file=sys.stderr)
        return b[0] and c[0] and c[1]
    except Exception as error:
        # Bad evidence or an incomplete verifier must not truncate the twelve rows.
        print(f"{case.name}: {error}", file=sys.stderr)
        return False


def main(root: Path = TRUSTED_DIR) -> int:
    valid = False
    try:
        manifest = tomllib.loads(read(root / "manifest.toml").decode())
        need(compact(manifest) == compact(dict(schema=1, ids=IDS)), "invalid corpus manifest")
        dirs = {p.name for p in root.iterdir() if unlinked(p).is_dir()}
        need(dirs == set(IDS), "case directory set differs")
        valid = True
    except ERRORS as error:
        print(error, file=sys.stderr)
    cases = [{"id": i, "outcome": "pass" if check_full_case(root / i) else "fail"} for i in IDS]
    print(json.dumps({"denominator": len(IDS), "cases": cases}, separators=(",", ":")))
    return int(not valid or any(row["outcome"] != "pass" for row in cases))


if __name__ == "__main__":
    if len(sys.argv) != 1:
        sys.exit("usage: check.py")
    sys.exit(main())
