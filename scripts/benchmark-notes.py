"""Measure native Notes with 100k synthetic files. Uses only a fresh temp folder."""
import base64
import os
from pathlib import Path
import subprocess
import tempfile
import wave

png = base64.b64decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=")
with tempfile.TemporaryDirectory(prefix="sakina-bench-") as root:
    for group in range(100):
        folder = Path(root) / f"Group {group:03}"
        folder.mkdir()
        for i in range(1000):
            n = group * 1000 + i
            body = f"# Entry {n:05}\n\nNext [[Entry {(n+1)%100000:05}]] and **field notes** for project {n%53}.\n\n"
            if n % 20 == 0:
                (folder / f"{n}.png").write_bytes(png)
                body += f"![[{n}.png]]\n"
            if n % 100 == 0:
                with wave.open(str(folder / f"{n}.wav"), "wb") as audio:
                    audio.setparams((1, 2, 8000, 0, "NONE", "not compressed"))
                    audio.writeframes(bytes(160))
                body += f"![[{n}.wav]]\n"
            if n % 157 == 0:
                body += "Summer is a good season for travel. #summer\n"
            if n % 701 == 0:
                body += "orchard\n"
            body += f"\n- [ ] Review report {n}\n\n" + ("Bring a map and plan the route. " * ((n * 11) % 47))
            (folder / f"Entry {n:05}.md").write_text(body, encoding="utf-8")
    subprocess.run(
        ["cargo", "test", "--release", "--locked", "-p", "sakina-app", "--lib",
         "benchmark_notebook", "--", "--ignored", "--nocapture"],
        cwd=Path(__file__).resolve().parents[1], check=True,
        env=dict(os.environ, SAKINA_BENCH_VAULT=root, SAKINA_BENCH_MEANING="1"),
    )
