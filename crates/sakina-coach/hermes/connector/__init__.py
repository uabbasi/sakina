"""Expose Sakina's prepared brief to the active Hermes profile."""

from datetime import datetime
import json
import os
from pathlib import Path
import re
import stat

from hermes_constants import get_hermes_home
from tools.registry import tool_error, tool_result


MAX_BYTES = 16 * 1024
ISO_DATETIME = re.compile(
    r"[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}"
    r"(?:\.[0-9]+)?(?:Z|[+-][0-9]{2}:[0-5][0-9])"
)
SKILL_DESCRIPTION = "Read the approved snapshot with sakina_read_brief, then draft what comes next and what to do first."


def _unique_object(pairs):
    result = dict(pairs)
    if len(result) != len(pairs):
        raise ValueError
    return result


def _read_brief(args, **_kwargs):
    if args != {}:
        return tool_error("This tool takes no arguments.")
    try:
        path = get_hermes_home() / "sakina-brief.json"
        # Check the opened file without following symlinks or waiting for a FIFO writer.
        fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
        try:
            info = os.fstat(fd)
            if not stat.S_ISREG(info.st_mode) or info.st_nlink != 1 or info.st_size > MAX_BYTES:
                raise ValueError
            with os.fdopen(fd, "rb", closefd=False) as stream:
                data = stream.read(MAX_BYTES + 1)
        finally:
            os.close(fd)
        if len(data) > MAX_BYTES:
            raise ValueError

        brief = json.loads(data.decode("utf-8"), object_pairs_hook=_unique_object)
        if not isinstance(brief, dict) or brief.keys() != {"version", "example", "preparedAt", "facts"}:
            raise ValueError
        if type(brief["version"]) is not int or brief["version"] != 1 or type(brief["example"]) is not bool:
            raise ValueError
        prepared_at = brief["preparedAt"]
        if not isinstance(prepared_at, str) or not ISO_DATETIME.fullmatch(prepared_at):
            raise ValueError
        datetime.fromisoformat(prepared_at.replace("Z", "+00:00"))

        facts = brief["facts"]
        if not isinstance(facts, list) or len(facts) > 8 or any(
            not isinstance(fact, str) or not fact.strip() or len(fact.encode("utf-8")) > 1000
            for fact in facts
        ):
            raise ValueError
        return tool_result(brief)
    except FileNotFoundError:
        return tool_error("Sakina's prepared brief is unavailable. Export a brief from Sakina and try again.")
    except (OSError, ValueError, RecursionError):
        return tool_error("Sakina's prepared brief is invalid. Export a new brief from Sakina and try again.")


def register(ctx):
    ctx.register_tool(
        name="sakina_read_brief",
        toolset="sakina",
        schema={
            "name": "sakina_read_brief",
            "description": "Read the prepared daily brief exported from Sakina to this Hermes profile.",
            "parameters": {"type": "object", "properties": {}, "additionalProperties": False},
        },
        handler=_read_brief,
    )
    ctx.register_skill("sakina-daily-brief", Path(__file__).with_name("SKILL.md"), SKILL_DESCRIPTION)
