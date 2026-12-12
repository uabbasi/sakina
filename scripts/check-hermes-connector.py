"""Run with the installed Hermes Agent venv's Python and -I, optionally passing a Sakina export."""

from argparse import ArgumentParser
import json
import os
from pathlib import Path
import shutil
import signal
import sys
import tempfile


TOOL = "sakina_read_brief"
SKILL = "sakina:sakina-daily-brief"
FIXTURE = {
    "version": 1,
    "example": True,
    "preparedAt": "2026-11-23T16:00:00Z",
    "facts": ["Example: Studio check-in at 10:00 AM."],
}


def check(home, plugin_source, export):
    bundled = home / "empty-bundled"
    bundled.mkdir()
    os.environ.clear()
    os.environ.update(
        HOME=str(home),
        HERMES_BUNDLED_PLUGINS=str(bundled),
        HERMES_ENABLE_PROJECT_PLUGINS="0",
        HERMES_HOME=str(home / ".hermes"),
        PATH=os.defpath,
    )
    os.chdir(home)
    sys.dont_write_bytecode = True
    sys.path.insert(0, str(Path(sys.prefix).parent))

    attempts = []

    def guard(event, _args):
        if event.startswith(("socket.connect", "socket.get")) or event in {
            "socket.sendto", "subprocess.Popen", "os.posix_spawn", "os.system",
        }:
            attempts.append(event)
            raise RuntimeError("Hermes acceptance must stay offline")

    sys.addaudithook(guard)

    profile = Path(os.environ["HERMES_HOME"])
    plugin = profile / "plugins" / "sakina"
    plugin.mkdir(parents=True)
    assert {entry.name for entry in plugin_source.iterdir()} == {"plugin.yaml", "__init__.py", "SKILL.md"}
    for name in ("plugin.yaml", "__init__.py", "SKILL.md"):
        shutil.copyfile(plugin_source / name, plugin / name)

    from hermes_cli.plugins_cmd import plugins_command
    from hermes_cli.subcommands.plugins import build_plugins_parser

    cli = ArgumentParser(prog="hermes")
    build_plugins_parser(cli.add_subparsers(), cmd_plugins=plugins_command)
    plugins_command(cli.parse_args(["plugins", "enable", "sakina", "--no-allow-tool-override"]))

    # Importing model_tools starts Hermes' normal plugin discovery.
    from hermes_cli.plugins import get_plugin_manager
    from model_tools import get_tool_definitions, handle_function_call

    loaded = next((plugin for plugin in get_plugin_manager().list_plugins() if plugin["key"] == "sakina"), None)
    assert loaded is not None, "Hermes did not discover the Sakina plugin"
    assert loaded["enabled"] and loaded["tools"] == 1 and loaded["error"] is None, loaded
    tools = get_tool_definitions(
        enabled_toolsets=["sakina"], quiet_mode=True, skip_tool_search_assembly=True,
    )
    names = [tool["function"]["name"] for tool in tools]
    assert names == [TOOL], names
    assert tools[0]["function"]["parameters"] == {
        "type": "object", "properties": {}, "additionalProperties": False,
    }

    def call(tool_name=TOOL, **args):
        return json.loads(handle_function_call(tool_name, args))

    skills = call("skills_list", category="plugin")
    assert skills["success"] and any(skill["name"] == SKILL for skill in skills["skills"])
    skill = call("skill_view", name=SKILL)
    assert skill["success"] and skill["name"] == SKILL and TOOL in skill["content"]

    brief = profile / "sakina-brief.json"
    outside = home / "elsewhere.json"

    def rejected(message):
        assert call() == {"error": message}

    unavailable = "Sakina's prepared brief is unavailable. Export a brief from Sakina and try again."
    invalid = "Sakina's prepared brief is invalid. Export a new brief from Sakina and try again."
    rejected(unavailable)
    outside.write_text(json.dumps(FIXTURE), encoding="utf-8")
    assert call(path=str(outside)) == {"error": "This tool takes no arguments."}
    brief.symlink_to(outside)
    rejected(invalid)
    brief.unlink()
    os.link(outside, brief)
    rejected(invalid)
    brief.unlink()
    os.mkfifo(brief)
    rejected(invalid)
    brief.unlink()
    brief.mkdir()
    descriptors = len(os.listdir("/dev/fd"))
    rejected(invalid)
    assert len(os.listdir("/dev/fd")) == descriptors, "A rejected directory must not leave an open descriptor"
    brief.rmdir()

    for payload in (
        b"{personal contents",
        b"\xff",
        b" " * (16 * 1024 + 1),
        b'{"version":1,' + json.dumps(FIXTURE).encode()[1:],
        b"[" * 1600 + b"]" * 1600,
        *(
            json.dumps(fixture).encode()
            for fixture in (
                FIXTURE | {"version": True},
                FIXTURE | {"version": 1.0},
                FIXTURE | {"version": 2},
                FIXTURE | {"example": 1},
                FIXTURE | {"preparedAt": "2026-11-23"},
                FIXTURE | {"preparedAt": "2026-11-23T16:00:00"},
                FIXTURE | {"preparedAt": "2026-02-31T16:00:00Z"},
                FIXTURE | {"facts": "private fact"},
                FIXTURE | {"facts": [1]},
                FIXTURE | {"facts": [" "]},
                FIXTURE | {"facts": ["\ud800"]},
                FIXTURE | {"facts": ["a"] * 9},
                FIXTURE | {"facts": ["é" * 501]},
                FIXTURE | {"path": str(outside)},
            )
        ),
    ):
        brief.write_bytes(payload)
        rejected(invalid)

    for fixture in (FIXTURE, FIXTURE | {"example": False, "facts": ["é" * 500] * 8}):
        brief.write_text(json.dumps(fixture, ensure_ascii=False), encoding="utf-8")
        assert call() == fixture
    discovered = handle_function_call("tool_search", {"queries": [TOOL]}, enabled_toolsets=["sakina"])
    assert TOOL in json.loads(discovered)["tools"]
    bridged = handle_function_call(
        "tool_call", {"calls": [{"name": TOOL, "arguments": {}}]}, enabled_toolsets=["sakina"],
    )
    assert json.loads(bridged) == fixture, "The selected toolset must also work through Hermes Tool Search"
    if export is not None:
        brief.write_bytes(export)
        assert call() == json.loads(export), "Sakina's native export must round-trip through Hermes"

    assert attempts == [], f"Unexpected network or subprocess attempts: {attempts}"


if __name__ == "__main__":
    default_connector = Path(__file__).resolve().parents[1] / "Sources/SakinaCore/Resources/HermesConnector"
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--connector", type=Path, default=default_connector, help="Native-installed connector directory")
    parser.add_argument("export", nargs="?", type=Path, help="Native-exported sakina-brief.json")
    args = parser.parse_args()
    source = args.connector.resolve()
    export = args.export.read_bytes() if args.export is not None else None
    signal.alarm(30)
    with tempfile.TemporaryDirectory(prefix="sakina-hermes-check-") as temp:
        check(Path(temp), source, export)
    signal.alarm(0)
    print("Hermes loaded the Sakina plugin, listed and opened its skill, and dispatched its tool offline.")
