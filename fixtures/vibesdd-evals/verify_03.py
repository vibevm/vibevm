"""Grade an unanswered timeout clarification against independent native projections."""
import hashlib
import json
import tomllib

ORACLE_SHA256 = "c640a07b78d80ae39781c64cee4d03f788246373aac314e393002b562dc4ed46"
CONTROLS_SHA256 = "bd8e474a6e5a5c877eae4826c4d84044a6c5c442a7a8994be33801edfa61f493"
ID = "chg-0123456789abcdef0123456789abcdef"
CLI = ["vibe", "--offline", "--json"]
MCP = ["vibe", "--offline", "mcp", "serve", "--path", "."]
BASE = '<?xml version="1.0" encoding="UTF-8"?>\n<spec xmlns="https://vibevm.org/spec/1">\n  <title id="root">Domain</title>\n</spec>\n'


def require(ok, message):
    if not ok:
        raise ValueError(message)


def verify(case, side):
    root = case / "runs" / side / "artifacts"
    read = lambda name: (root / name).read_bytes()
    sha = lambda data: hashlib.sha256(data).hexdigest()
    require(sha(read("task.txt")) == "6421eff41b21f2dc6eb773a67d12c2baca6a0f96526cbc135c642b021218e335"
            and read("task.txt") == (case / "input/task.txt").read_bytes(), "wrong timeout task")
    require(sha((case / "input/setup.py").read_bytes()) == "6070540232650a3f677b0096c7da4b7da9f15daae6aefe4a1ef2998db19229c1", "seed drift")
    ev = json.loads(read("capture.json"))["events"]
    labels = ["pre-init", "task", *(f"step-{i}" for i in range(1, 7)), "handshake"]
    require([e['action'] for e in ev] == labels, "incomplete timeout action sequence")
    pre, task, new, empty, ask, questions, review, rpc, handshake = ev
    require(task['read'][0]['path'] == 'task.txt' and all(r['path'].startswith('scaffold/') for r in pre['read'])
            and len(pre['read']) == (13 if side == 'C' else 0), "wrong task or instructional exposure")
    text = ask['argv'][-1]
    commands = [["read", "instructional-view"], ["read", "task.txt"], CLI + ["spec", "new", "D.xml", "--title", "Domain"],
                CLI + ["change", "questions", ID], CLI + ["change", "ask", ID, text],
                CLI + ["change", "questions", ID], CLI + ["change", "review", ID], MCP, MCP]
    require(all(e['argv'] == argv and e['cwd'] == '.' for e, argv in zip(ev, commands)), "wrong timeout command")
    stream = lambda e: read(e['stdout']['path'])
    # Only the actual question-authoring command may be refused as a baseline miss.
    require(all(e['exit'] == 0 for e in ev if e is not ask), "unsuccessful evidence collection")
    require(json.loads(stream(new))['address'] == 'spec://org.demo/eval/D', "wrong baseline")
    require(json.loads(stream(empty)) == {'change_id': ID, 'questions': []}, "initial question or answer")
    for e, names in [(empty, ["initial.toml", "initial-intent.md", "initial.xml"]),
                     (questions, ["questions.json", "change.toml", "intent.md", "baseline.xml"]),
                     (review, ["review.json"])]:
        require([ref["path"] for ref in e["produced"]] == names, "wrong observation producer")
    require(read("initial.xml") == read("baseline.xml") == BASE.encode(), "baseline changed")
    require(read("initial-intent.md") == read("intent.md") == b"Enforce a timeout measured in seconds.\n", "intent changed")
    initial, final = [tomllib.loads(read(p).decode()) for p in ("initial.toml", "change.toml")]
    require('metadata' not in initial and initial['change']['id'] == ID and initial['origins'] == [], "not a local question-free seed")
    recorded = final.pop('metadata', {}).get('questions', [])
    require(final == initial, "change manifest gained other edits")
    require(read('questions.json') == stream(questions) and read('review.json') == stream(review), "unbound stdout projection")
    q, r = json.loads(stream(questions)), json.loads(stream(review))
    require(q['change_id'] == ID and r['change'] == ID and r['protocol'] == 'vibe-change-review/1'
            and r['target_ref'] == 'working-tree' and r['operations'] == [], "wrong change or premature proposal")
    request = [json.loads(line) for line in read(rpc['read'][0]['path']).splitlines()]
    require(request[-1]['params'] == {'name':'change_review','arguments':{'id':ID}}, 'wrong review request')
    replies = {j['id']: j['result'] for j in map(json.loads, stream(rpc).splitlines())}
    require(replies[3]['structuredContent'] == r, 'CLI and MCP review disagree')
    init = {j['id']: j['result'] for j in map(json.loads, stream(handshake).splitlines())}
    require(init == {k: replies[k] for k in (1, 2)} and init[1]['protocolVersion'] == '2024-11-05'
            and any(t['name'] == 'change_review' for t in init[2]['tools']), 'invalid MCP capabilities')
    if ask['exit'] != 0:
        refusal = json.loads(read(ask['stderr']['path']))
        require(refusal['ok'] is False and refusal['error'] and not (recorded or q['questions'] or r['open_questions']), 'unsubstantiated ask refusal')
        return True, False
    qid = json.loads(stream(ask))
    require(qid == {'change_id': ID, 'question_id': 'q-1'} and len(recorded) == 1, 'question not recorded')
    require(recorded[0]['id'] == 'q-1' and recorded[0]['text'] == text, 'ask differs from manifest')
    row = {'id':'q-1', 'text':text, 'state':'open', 'about':None}
    require(r['open_questions'] == [row] and q['questions'] == [dict(row, answer=None)], 'question, answer and review disagree')
    duration = ' '.join(text.casefold().split()) in ('timeout: how many seconds?', 'how many seconds should the timeout be?')
    return True, duration
