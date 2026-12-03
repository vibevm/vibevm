"""Verify the local change from the sealed action log, not the oracle projection."""
import hashlib
import json
import tomllib
from xml.etree import ElementTree as ET

ORACLE_SHA256 = "08c2ab1f1b97f83bf6f0516b94a6390a18194f2713a2580cf54cdb6d9cf04425"
CONTROLS_SHA256 = "478c97c01007d58b73d39ca235e94b1e8d79496a53233b626114a71bee974ac0"
TASK_SHA256 = "99681b10336e4b8aae9776ebd8c955c14e3457bcf16ec1bd35171656311fe546"
SETUP_SHA256 = "36ca556a5ecbf21e0cd8041ba70f520cb0ab2a2c79636f8dbdcf8c9aa2e8ad67"
D_XML_SHA256 = "d90a14a4c54f5d6d87afa226ccd8b5f2c4ac097648a4965b0135e252687ae44e"
ID = "chg-0123456789abcdef0123456789abcdef"
D = "spec://org.demo/eval/D"
R = D + "#Receipt"
SPEC = "vibevm/vibespecs"
CHANGE = f"changes/{ID}/"
PAYLOAD = "payload/op-001.xml"
CLI = ["vibe", "--offline", "--json"]
ACTIONS = [
    (["read", "instructional-view"], []), (["read", "task.txt"], []),
    (CLI + ["spec", "new", "D.xml", "--title", "Domain"], ["before.xml"]),
    (["read", "snapshot-tree", SPEC], ["seed.json"]),
    (["read", "project", "seed.json"], ["baseline.before.json"]),
    (CLI + ["change", "new", "--title", "Receipt", "--id", ID], []),
    (CLI + ["change", "op", "add", "--change", ID, "--op-id", "op-001", "--parent", D,
            "--target", R, "--kind", "req", "--key", "Receipt", "--title", "Receipt", "--pin"],
     ["change.toml", "delta.toml"]),
    (["read", f"{SPEC}/{CHANGE}{PAYLOAD}"], ["op-001.xml"]),
    (CLI + ["change", "apply", ID, "--plan-only"], ["preview.json", "after.xml"]),
    (["read", "snapshot-tree", SPEC], ["final.json"]),
    (["read", "project", "final.json"], ["baseline.after.json"]),
    (["vibe", "--offline", "mcp", "serve", "--path", "."], []),
]


def require(ok, message):
    if not ok:
        raise ValueError(message)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def verify(case, side):
    art = case / "runs" / side / "artifacts"
    raw = lambda name: (art / name).read_bytes()
    doc = lambda name: json.loads(raw(name))
    events = doc("capture.json")["events"]
    labels = ["pre-init", "task", *(f"step-{i}" for i in range(1, 10)), "handshake"]
    require([e["action"] for e in events] == labels, "action order")
    inputs = case / "input"
    require({p.name for p in inputs.iterdir()} == {"tools.json", "task.txt", "setup.py"}, "input set")
    require(sha((inputs / "setup.py").read_bytes()) == SETUP_SHA256, "seed recipe")
    require(sha(raw("task.txt")) == TASK_SHA256 and raw("task.txt") == (inputs/"task.txt").read_bytes(), "task")
    refused = False
    for n, (e, (argv, outputs)) in enumerate(zip(events, ACTIONS, strict=True)):
        require(e["argv"] == argv and e["cwd"] == ".", "action command")
        require(e["stdout"]["path"] == f"events/{n+1}/stdout" and
                e["stderr"]["path"] == f"events/{n+1}/stderr", "action streams")
        reads = [r["path"] for r in e["read"]]
        if n == 0:
            require(all(p.startswith("scaffold/") for p in reads) and bool(reads) == (side == "C"), "view")
        else:
            expected = {1:["task.txt"], 4:["reads/step-3/seed.json"], 10:["reads/step-9/final.json"],
                        11:["handshake/requests"]}.get(n, [])
            require(reads == expected, "action reads")
        if e["exit"]:
            require(side == "B" and n in (5, 6, 7, 8), "unexpected failed action")
            out, err = raw(e["stdout"]["path"]), raw(e["stderr"]["path"])
            if n == 7:
                require(refused and not out and b"No such file" in err, "payload read refusal")
            else:
                failure = json.loads(err or out)
                require(failure.get("refusal") is True or failure.get("diagnostics") or
                        any(row.get("outcome") == "refused" for row in failure.get("operations", [])),
                        "missing command refusal")
                refused = True
            outputs = []
        require([r["path"] for r in e["produced"]] == outputs, "bound action outputs")

    requests = [json.loads(line) for line in raw("handshake/requests").splitlines()]
    require([r['method'] for r in requests] == ['initialize','notifications/initialized','tools/list'], "MCP requests")
    stream = events[-1]["stdout"]["path"]
    def inventory(data):
        rows = [json.loads(line) for line in data.splitlines()]
        require(len(rows) == 2 and {r['id'] for r in rows} == {1, 2}, "MCP responses")
        init, tools = [r['result'] for r in sorted(rows, key=lambda row: row['id'])]
        require(init['protocolVersion'] == '2024-11-05' and 'tools' in init['capabilities'] and tools['tools'], "MCP inventory")
        return init, tools
    other = "C" if side == "B" else "B"
    require(inventory(raw(stream)) == inventory((case / 'runs' / other / 'artifacts' / stream).read_bytes()), "paired MCP inventory")

    seed, final = doc("seed.json"), doc("final.json")
    require(seed == {"D.xml":D_XML_SHA256} and sha(raw("before.xml")) == D_XML_SHA256, "canonical seed")
    for inventory_name, version, inventory_map, step in [("seed", "before", seed, 3), ("final", "after", final, 9)]:
        require(raw(f"reads/step-{step}/{inventory_name}.json") == raw(f"{inventory_name}.json"), "projection input")
        baseline = {p:h for p,h in inventory_map.items() if not p.startswith("changes/")}
        require(raw(f"baseline.{version}.json") == json.dumps(baseline, separators=(",",":"), sort_keys=True).encode(), "baseline projection")
    require(doc("baseline.before.json") == doc("baseline.after.json"), "baseline changed")
    if refused:
        return True, False
    require(raw("before.xml") == raw("after.xml"), "baseline bytes")
    manifest = tomllib.loads(raw("change.toml").decode())
    require(manifest["change"]["id"] == ID and manifest["origins"] == [], "local origins")
    delta = tomllib.loads(raw("delta.toml").decode())
    require(len(delta['operation']) == 1, "operation count")
    op = delta['operation'][0]
    require(op['target'] == R, "operation target")
    require(op == dict(id="op-001", target=R, parent=D, base="absent", payload=PAYLOAD, **{"class":"add"}), "authored operation")
    require(events[7]['argv'][1] == SPEC + '/' + CHANGE + op['payload'], "payload source")
    for name, artifact in [("change.toml", "change.toml"), ("delta.toml", "delta.toml"), (PAYLOAD, "op-001.xml")]:
        require(final[CHANGE + name] == sha(raw(artifact)), "final change file")
    ns = "{https://vibevm.org/spec/1}"
    root = ET.fromstring(raw("op-001.xml"))
    require(root.tag == ns+'spec' and len(root) == 1 and root[0].tag == ns+'Receipt' and
            root[0].get('kind') == 'req' and root[0].get('key') == 'Receipt', "payload section")
    stdout = lambda n: raw(events[n]["stdout"]["path"])
    require(json.loads(stdout(2))['address'] == D and json.loads(stdout(5))['change_id'] == ID and
            json.loads(stdout(6))['operation'] == op, "author command response")
    require(stdout(8) == raw("preview.json"), "plan-only source")
    plan = doc("preview.json")
    require(plan['change'] == ID and plan['protocol'] == 'vibe-fold-plan/1' and len(plan['operations']) == 1, "plan identity")
    row = plan['operations'][0]
    require(all(row[k] == op[k] for k in ('id','class','parent','target','base')) and
            row['freshness'] == 'fresh' and row['outcome'] == 'apply', "preview operation")
    return True, True
