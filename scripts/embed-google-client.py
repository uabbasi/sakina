"""Stage only a public Desktop OAuth client. Run before signing the Mac app."""
import json
import re
import sys
from pathlib import Path


def stage(source: Path, destination: Path):
    with source.open("rb") as stream:
        raw = stream.read(65_537)
    if len(raw) > 65_536:
        raise ValueError
    data = json.loads(raw)
    if not isinstance(data, dict) or set(data) != {"installed"}:
        raise ValueError
    client = data["installed"]
    if not isinstance(client, dict):
        raise ValueError
    identifier = client.get("client_id")
    if not isinstance(identifier, str) or len(identifier) > 512 or not re.fullmatch(
        r"[A-Za-z0-9_-]+\.apps\.googleusercontent\.com", identifier
    ):
        raise ValueError
    # Google Desktop client secrets are distributed client identifiers.
    # User grants, API keys and server credentials never belong in the bundle.
    fields = {"client_id": identifier}
    if "client_secret" in client:
        field = client["client_secret"]
        if not isinstance(field, str) or not re.fullmatch(r"[A-Za-z0-9_-]{1,512}", field):
            raise ValueError
        fields["client_secret"] = field
    with destination.open("x", encoding="utf-8") as stream:
        json.dump({"installed": fields}, stream)


if __name__ == "__main__":
    try:
        stage(Path(sys.argv[1]), Path(sys.argv[2]))
    except (ValueError, OSError, IndexError, RecursionError):
        raise SystemExit("Cannot stage Google sign-in. Check the Desktop app client JSON and output folder.") from None
