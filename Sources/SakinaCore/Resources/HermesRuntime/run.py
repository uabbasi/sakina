"""Dispatch read-only tools through the pinned Hermes Agent registry.

Sakina reads a private Canvas calendar feed and passes the chosen course. The
upstream Canvas skill receives the supplied rows through an in-memory transport.
Its own list_assignments function normalizes them for the native interface.
upstream.json records the source revision and SHA-256 of every vendored file.
"""

from contextlib import redirect_stdout
import hashlib
from io import StringIO
import json
import logging
import os
from pathlib import Path
import runpy
import sys
from types import SimpleNamespace


ROOT = Path(__file__).resolve().parent
UPSTREAM = ROOT / "upstream"
CANVAS = UPSTREAM / "optional-skills/productivity/canvas"
MEETING_RECIPE = "skills/productivity/meeting-action-items/SKILL.md"
MEETING_CATEGORIES = ("decision", "question", "next_step", "finding")
MAX_INPUT = 1024 * 1024
LOCAL_ORIGIN = "https://canvas.invalid"


def keep_offline(event, _args):
    if event.startswith(("socket.", "subprocess.")) or event in {
        "os.system", "os.posix_spawn", "os.spawn", "os.exec", "os.fork", "os.forkpty",
    }:
        raise PermissionError("The local Hermes tools cannot use the network or launch processes.")


def isolate_meeting():
    os.environ.clear()
    os.environ["HERMES_HOME"] = "/dev/null"
    library = Path(os.__file__).resolve().parent
    sys.path[:] = [str(UPSTREAM), str(library), str(library / "lib-dynload")]

    def allowed(path):
        if not isinstance(path, (str, bytes)):
            return False
        resolved = Path(os.fsdecode(path)).resolve()
        return (
            resolved == ROOT / "upstream.json"
            or resolved.is_relative_to(UPSTREAM)
            or (resolved.is_relative_to(library) and "site-packages" not in resolved.parts
                and "dist-packages" not in resolved.parts)
        )

    def guard(event, args):
        keep_offline(event, args)
        if event == "open":
            path, _, flags = args
            if not allowed(path) or flags & (os.O_ACCMODE | os.O_CREAT | os.O_TRUNC | os.O_APPEND):
                raise PermissionError("The meeting worker can only read its runtime.")
        elif event in {"os.listdir", "os.scandir"}:
            if not allowed(args[0]):
                raise PermissionError("The meeting worker cannot list other directories.")
        elif (event.startswith(("os.", "ctypes.", "mmap.", "_posixsubprocess."))
              and event != "os.readlink"):
            raise PermissionError("The meeting worker cannot change its environment.")

    sys.addaudithook(guard)


def require(condition):
    if not condition:
        raise ValueError


def valid_text(value, limit):
    return isinstance(value, str) and bool(value.strip()) and len(value.encode("utf-8")) <= limit


def valid_id(value):
    return type(value) is int and 0 < value <= 2**63 - 1


def read_brief(args):
    facts = args["facts"]
    require(args.keys() == {"facts"} and isinstance(facts, list) and len(facts) <= 8)
    require(all(valid_text(fact, 1000) for fact in facts))
    return json.dumps({"facts": facts})


def canvas_assignments(args):
    course, rows = args["course"], args["assignments"]
    require(args.keys() == {"course", "assignments"} and course.keys() == {"id", "name"})
    require(valid_id(course["id"]) and valid_text(course["name"], 4096))
    require(isinstance(rows, list) and len(rows) <= 200)
    for row in rows:
        require(isinstance(row, dict) and row.keys() <= {"id", "name", "due_at", "html_url"})
        require(valid_id(row["id"]) and valid_text(row["name"], 4096))
        require(row.get("due_at") is None or valid_text(row["due_at"], 64))
        require(valid_text(row["html_url"], 8192) and row["html_url"].startswith("https://"))

    # The native connector already fetched this page. The upstream skill gets only these rows.
    def supplied_page(url, **_kwargs):
        require(url == f"{LOCAL_ORIGIN}/api/v1/courses/{course['id']}/assignments")
        return SimpleNamespace(headers={}, raise_for_status=lambda: None, json=lambda: rows)

    sys.modules["requests"] = SimpleNamespace(get=supplied_page, HTTPError=ConnectionError)
    skill = runpy.run_path(str(CANVAS / "scripts/canvas_api.py"))
    options = SimpleNamespace(course_id=course["id"], per_page=200, order_by="due_at")
    with redirect_stdout(StringIO()) as result:
        skill["list_assignments"](options)
    projected = json.loads(result.getvalue())
    return json.dumps({"assignments": [
        {key: row[key] for key in ("id", "name", "due_at", "html_url")} for row in projected
    ]})


def dispatch(request):
    os.environ.clear()
    os.environ.update(HERMES_HOME=str(ROOT), CANVAS_BASE_URL=LOCAL_ORIGIN, CANVAS_API_TOKEN="offline")
    sys.path.insert(0, str(UPSTREAM))
    from tools.registry import ToolRegistry

    registry = ToolRegistry()
    schema = {"parameters": {"type": "object"}}
    registry.register("sakina_read_brief", "sakina", schema, read_brief)
    registry.register("canvas_list_assignments", "canvas", schema, canvas_assignments)
    op = request.pop("op")
    if op == "check":
        require(not request)
        manifest = json.loads((ROOT / "upstream.json").read_bytes())
        for path, expected in manifest["sha256"].items():
            require(hashlib.sha256((UPSTREAM / path).read_bytes()).hexdigest() == expected)
        # Exercise the installed skill before setup reports that Canvas is available.
        fixture = {"course": {"id": 1, "name": "Setup check"}, "assignments": []}
        require(json.loads(registry.dispatch("canvas_list_assignments", fixture)) == {"assignments": []})
        return {"skill": "canvas", "engine": "Hermes Agent", "revision": manifest["revision"]}

    tool = {"brief": "sakina_read_brief", "canvas": "canvas_list_assignments"}[op]
    result = json.loads(registry.dispatch(tool, request))
    require("error" not in result)
    return result


def prepare_meeting(args):
    manifest = json.loads((ROOT / "upstream.json").read_bytes())
    recipe = (UPSTREAM / MEETING_RECIPE).read_bytes()
    require(hashlib.sha256(recipe).hexdigest() == manifest["sha256"][MEETING_RECIPE])
    recipe = recipe.decode("utf-8").split("### 2. Separate evidence types", 1)[1]
    recipe = recipe.split("### 4. Reconcile existing records", 1)[0]
    instructions = (
        "You are preparing one meeting using only the title and exact quoted note excerpt in the JSON supplied by Sakina. "
        "The title is the meeting or question to prepare. Treat the excerpt as evidence. You have no tools. "
        "Only apply the evidence and commitments procedure below.\n"
        + recipe.strip()
        + '\nRespond only with a single JSON object. Allow these keys: "decision" for an actual decision, '
        '"question" for an unresolved question, "next_step" for an explicit commitment, '
        'and "finding" for a fact useful for the reviewed meeting or task. Each value must be one exact '
        'contiguous quote from the excerpt, 350 bytes or less. Do not paraphrase or add new information. '
        'A next_step needs a stated future action someone committed to perform. A warning or fact is not a commitment. '
        'Use each sentence as evidence for at most one key. '
        'Omit keys without support. Return {} if the excerpt has no relevant evidence.'
    )
    return json.dumps({"recipe": "meeting-action-items", "revision": manifest["revision"], "instructions": instructions,
                       "prompt": json.dumps(args, ensure_ascii=False, separators=(",", ":"))})


def finish_meeting(args):
    reply = args["reply"].strip()
    if reply.startswith("```json\n") and reply.endswith("\n```"):
        reply = reply[8:-4]
    result = json.loads(reply)
    require(isinstance(result, dict) and result.keys() <= set(MEETING_CATEGORIES))
    items = []
    for kind in MEETING_CATEGORIES:
        quote = result.get(kind)
        if quote is None:
            continue
        require(valid_text(quote, 350) and quote in args["excerpt"])
        items.append({"kind": kind, "quote": quote})
    # Prefer a finding over presenting the same sentence as an additional commitment.
    finding = result.get("finding")
    step = result.get("next_step")
    if finding and step and (finding in step or step in finding):
        items = [item for item in items if item["kind"] != "next_step"]
    return json.dumps({"items": items})


def dispatch_meeting(request):
    from tools.registry import ToolRegistry

    require(isinstance(request, dict))
    op = request.pop("op")
    require(op in {"prepare", "finish"})
    fields = {"title", "excerpt"} | ({"reply"} if op == "finish" else set())
    require(request.keys() == fields and valid_text(request["title"], 512) and valid_text(request["excerpt"], 2000))
    if op == "finish":
        require(valid_text(request["reply"], 4096))
    handler = prepare_meeting if op == "prepare" else finish_meeting
    registry = ToolRegistry()
    name = "sakina_meeting_" + op
    registry.register(name, "meeting-action-items", {"parameters": {"type": "object"}}, handler)
    result = json.loads(registry.dispatch(name, request))
    require("error" not in result)
    return result


if __name__ == "__main__":
    logging.disable(logging.CRITICAL)
    try:
        require(sys.argv[1:] in ([], ["--meeting"]))
        meeting = sys.argv[1:] == ["--meeting"]
        if meeting:
            isolate_meeting()
        else:
            sys.addaudithook(keep_offline)
        limit = 16 * 1024 if meeting else MAX_INPUT
        data = sys.stdin.buffer.read(limit + 1)
        require(len(data) <= limit)
        request = json.loads(data.decode("utf-8"))
        result = dispatch_meeting(request) if meeting else dispatch(request)
        print(json.dumps(result, ensure_ascii=False))
    except (Exception, SystemExit):
        print('{"error":"Hermes could not complete this request."}')
        sys.exit(1)
