"""Rebuild the bundled English model from a pinned MinishLab release."""
import hashlib
import json
from pathlib import Path
import struct
from urllib.request import urlopen

root = Path(__file__).parent
url = "https://huggingface.co/minishlab/potion-base-2M/resolve/389b9f64be5aa4ae7a6bc6fe95ef20ce485ae5da/"


def read(name, digest):
    with urlopen(url + name, timeout=60) as response:
        data = response.read()
    if hashlib.sha256(data).hexdigest() != digest:
        raise ValueError(name)
    return data


vocab = read("vocab.txt", "1394523a67ddd404a825428018c0582a6998bcfa044ecbcbf1f4d71adb94c61c")
model = read("model.safetensors", "f95ffde02ad06f63ae38eb9d400038cd5ccaf8411ec3cb650c6025113f96cbb8")
offset = 8 + struct.unpack_from("<Q", model)[0]
info = json.loads(model[8:offset])["embeddings"]
assert info["shape"] == [len(vocab.splitlines()), 64] and info["dtype"] == "F32"
rows = bytearray()
for row in struct.iter_unpack("<64f", model[offset:]):
    scale = max(map(abs, row)) / 127 or 1
    rows.extend(struct.pack("<f64b", scale, *(round(x / scale) for x in row)))
(root / "potion.bin").write_bytes(rows)
(root / "vocab.txt").write_bytes(vocab)
