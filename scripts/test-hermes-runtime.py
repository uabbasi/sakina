"""Verify the bundled Hermes runner offline with Python 3.11–3.13."""

import json
from pathlib import Path
import subprocess
import sys
import tempfile


RUNNER = Path(__file__).resolve().parents[1] / "Sources/SakinaCore/Resources/HermesRuntime/run.py"
REVISION = "6005aa1fd9aac8b1024ace50fec8cd1c85a04bae"

# Trace the actual upstream functions and fail on any network or process attempt.
HARNESS = """
import runpy, sys
seen = set()
attempts = []
def offline(event, args):
    if event.startswith(("socket.", "subprocess.")) or event in {"os.system", "os.posix_spawn", "os.exec", "os.fork"}:
        attempts.append(event)
        raise AssertionError(event)
def trace(frame, event, arg):
    if event == "call":
        code = frame.f_code
        if code.co_filename.endswith("upstream/tools/registry.py") and code.co_name == "dispatch":
            seen.add("dispatch")
        if code.co_filename.endswith("canvas/scripts/canvas_api.py") and code.co_name == "list_assignments":
            seen.add("list_assignments")
sys.addaudithook(offline)
sys.setprofile(trace)
runner, mode, *expected = sys.argv[1:]
sys.argv = [runner] + (["--meeting"] if mode == "meeting" else [])
try:
    runpy.run_path(runner, run_name="__main__")
finally:
    assert not attempts, attempts
    assert set(expected) <= seen, seen
"""


def call(request, traced=(), success=True, meeting=False):
    data = request if isinstance(request, bytes) else json.dumps(request).encode()
    result = subprocess.run(
        [sys.executable, "-I", "-B", "-S", "-c", HARNESS, str(RUNNER), "meeting" if meeting else "general", *traced],
        input=data, capture_output=True, timeout=10,
    )
    assert result.stderr == b"", result.stderr
    assert result.returncode == (0 if success else 1), result.stdout
    reply = json.loads(result.stdout)
    if not success:
        assert reply == {"error": "Hermes could not complete this request."}
    return reply


def test_meeting():
    fishing = "We cannot predict the effect that wind, rain, freshwater runoff, and other short-term meteorological events will have on the tides."
    title = "What should the Harbor tide chart handout say about the weather?"
    question = "Which conditions can make the prediction inaccurate?"
    evidence = "Read the tide chart first. We agreed to include a weather note. " + question + "\n\nNOAA Tides & Currents: " + fishing
    request = {"op": "prepare", "title": title, "excerpt": evidence}
    prepared = call(request, ("dispatch",), meeting=True)
    assert prepared["recipe"] == "meeting-action-items" and prepared["revision"] == REVISION
    assert "Do not turn brainstorming into decisions" in prepared["instructions"]
    assert "tracker connector" not in prepared["instructions"]
    assert json.loads(prepared["prompt"]) == {"title": title, "excerpt": evidence}
    finish = request | {"op": "finish"}
    selected = {"question": question, "finding": fishing}
    reply = call(finish | {"reply": json.dumps(selected)}, ("dispatch",), meeting=True)
    assert reply["items"] == [{"kind": "question", "quote": question}, {"kind": "finding", "quote": fishing}]
    assert call(finish | {"reply": json.dumps(selected | {"next_step": fishing})}, meeting=True) == reply
    assert fishing not in evidence.partition(". ")[0] and fishing in reply["items"][1]["quote"]
    for invalid in (
        request | {"source_path": "/tmp/private"},
        request | {"endpoint": "https://example.test/"},
        request | {"excerpt": "é" * 1001},
        request | {"op": "canvas"},
        finish | {"reply": '{"next_step":"A sentence absent from the note."}'},
        finish | {"reply": '{"shell":"'+ question +'"}'},
    ):
        call(invalid, success=False, meeting=True)
    canary_probe = """
import runpy, sys
runner, canary = sys.argv[1:]
sys.argv = [runner, "--meeting"]
runpy.run_path(runner, run_name="__main__")
for mode in ("r", "w"):
    try:
        open(canary, mode)
    except PermissionError:
        continue
    raise AssertionError("Worker could open outside its isolation boundary")
"""
    with tempfile.TemporaryDirectory() as directory:
        canary = Path(directory) / "private.txt"
        canary.write_text("outside file")
        subprocess.run([sys.executable, "-I", "-B", "-S", "-c", canary_probe, str(RUNNER), str(canary)],
                       input=json.dumps(request).encode(), stdout=subprocess.DEVNULL, check=True, timeout=10)
        assert canary.read_text() == "outside file"


if __name__ == "__main__":
    # Exercise the production hook without making a real connection or starting a process.
    probe = """
import runpy, sys
runner = sys.argv.pop()
runpy.run_path(runner, run_name="__main__")
for event in ["socket.connect", "socket.getaddrinfo", "subprocess.Popen", "os.posix_spawn", "os.exec", "os.system"]:
    try:
        sys.audit(event)
    except PermissionError:
        continue
    raise AssertionError(event)
"""
    subprocess.run([sys.executable, "-I", "-B", "-S", "-c", probe, str(RUNNER)],
                   input=b'{"op":"check"}', stdout=subprocess.DEVNULL, check=True, timeout=10)
    canvas_trace = ("dispatch", "list_assignments")
    assert call({"op": "check"}, canvas_trace) == {"engine": "Hermes Agent", "skill": "canvas", "revision": REVISION}
    facts = ["Next up is the example workshop.", "Due today: send the reading notes."]
    assert call({"op": "brief", "facts": facts}, ["dispatch"]) == {"facts": facts}
    assignment = {"id": 29, "name": "Practice", "due_at": "2026-11-29T19:00:00Z",
                  "html_url": "https://school.example/courses/7/assignments/29"}
    course = {"id": 7, "name": "Example course"}
    request = {"op": "canvas", "course": course, "assignments": [assignment]}
    assert call(request, canvas_trace) == {"assignments": [assignment]}
    undated = {key: value for key, value in assignment.items() if key != "due_at"}
    assert call(request | {"assignments": [undated]}) == {"assignments": [undated | {"due_at": None}]}
    for invalid in (
        request | {"token": "private"},
        request | {"assignments": [assignment | {"description": "private"}]},
        request | {"assignments": [assignment] * 201},
        {"op": "brief", "facts": ["private"] * 9},
        {"op": "brief", "facts": ["é" * 501]},
        {"op": "terminal"},
        b"invalid JSON",
        b" " * (1024 * 1024 + 1),
    ):
        call(invalid, success=False)
    test_meeting()
    print("Hermes dispatched the brief, Canvas and isolated meeting-prep tools offline.")
