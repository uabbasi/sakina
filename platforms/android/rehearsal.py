"""Run only against a fresh, unshared API 36 emulator with fictional records."""
from __future__ import annotations

import json
import os
from pathlib import Path
import re
import struct
import subprocess
import sys
import tempfile
import time
import xml.etree.ElementTree as ET

SDK = Path(os.environ["ANDROID_HOME"])
ADB = SDK / "platform-tools/adb"
TOOLS = SDK / "build-tools/36.0.0"
PORT = 5582
SERIAL = f"emulator-{PORT}"
APP = "io.abbasi.daybook.dev"
ROOT = "files/data/org.sakina.rune"
PENDING = "pending-android-transfer.json"
WORKSPACE = "workspace.json"


def require(ok, message):
    if not ok:
        raise RuntimeError(message)


def run(*args, **kwargs):
    return subprocess.check_output(args, timeout=120, **kwargs).decode().strip()


def verify(directory):
    signatures = set()
    for file, package, launcher, code in [
        ("legacy.apk", APP, "MainActivity", 13),
        ("rune.apk", APP, "RehearsalActivity", 14),
        ("tests.apk", APP + ".test", None, None),
    ]:
        apk = directory / file
        manifest = run(TOOLS / "aapt2", "dump", "badging", apk)
        require(f"package: name='{package}' " in manifest, f"Unexpected app ID in {file}")
        if launcher:
            require("application-debuggable" in manifest and f"versionCode='{code}'" in manifest,
                    f"Expected debug build {code}")
            require(f"launchable-activity: name='org.myfastingapp.app.{launcher}'" in manifest,
                    f"Unexpected launcher in {file}")
        certificates = run(TOOLS / "apksigner", "verify", "--print-certs", apk)
        digest = re.findall(r"certificate SHA-256 digest: ([a-fA-F0-9]+)", certificates)
        require(len(digest) == 1, "Expected a single debug signing certificate")
        signatures.add(digest[0])
    require(len(signatures) == 1, "Different development signers")


def wait(check, description, seconds=20):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        result = check()
        if result:
            return result
        time.sleep(0.35)
    raise RuntimeError(f"Timed out waiting for {description}")


def exercise(directory, transport):
    def device(*args):
        return run(ADB, "-t", transport, *args)

    def shell(*args):
        return device("shell", *args)

    def read(name):
        return device("exec-out", "run-as", APP, "cat", f"{ROOT}/{name}")

    def exists(name):
        return name in shell("run-as", APP, "ls", ROOT).splitlines()

    def install(name, *flags):
        require("Success" in device("install", *flags, directory / name), f"Install failed for {name}")

    def legacy(stage):
        report = shell("am", "instrument", "-w", "-e", "rehearsal", stage, "-e", "class",
                       "org.myfastingapp.app.UpgradeRehearsalTest",
                       APP + ".test/androidx.test.runner.AndroidJUnitRunner")
        require("OK (1 test)" in report, f"Legacy checks failed\n{report}")
        print(f"Passed legacy Room and DataStore checks ({stage})", flush=True)

    def launch(activity):
        component = f"{APP}/org.myfastingapp.app.{activity}"
        require("Status: ok" in shell("am", "start", "-W", "-n", component), "Launch failed")

    def review():
        launch("RehearsalActivity")
        require(not exists(PENDING) and not exists(WORKSPACE), "Read before approval")
        shell("uiautomator", "dump", "/data/local/tmp/review.xml")
        ui = ET.fromstring(device("exec-out", "cat", "/data/local/tmp/review.xml"))
        button = ui.find(".//node[@text='Review copy']")
        require(button is not None and button.get("package") == APP, "Expected copy permission dialog")
        left, top, right, bottom = map(int, re.findall(r"\d+", button.get("bounds")))
        shell("input", "tap", str((left + right) // 2), str((top + bottom) // 2))
        wait(lambda: exists(PENDING), "Room snapshot")
        require(not exists(WORKSPACE), "Workspace saved without a second confirmation")
        raw = read(PENDING)
        require("content://private" not in raw, "Private URI copied")
        snapshot = json.loads(raw)
        require(snapshot["journal"]["schemaVersion"] == 4, "Wrong schema")
        require(snapshot["journal"]["sessions"][0]["startEpochMillis"] == 1791234567000,
                "Wrong fast start")
        require(snapshot["journal"]["weights"][0]["weightKg"] == 79.5, "Wrong weight")
        require(snapshot["journal"]["mood"]["entries"][0]["uid"] == "rehearsal", "Wrong mood")
        require(snapshot["journal"]["settings"]["targetWeightKg"] == 74.25, "Lost target")
        require(snapshot["statement"][0]["dollars"] == "-10.25", "Wrong amount")
        require("Synthetic rehearsal task" in snapshot["tasksMarkdown"], "Lost task")
        require(snapshot["notes"][0]["body"] == "Synthetic rehearsal note", "Lost note")
        return snapshot

    def choose(index):
        # Rune draws its own controls. Only tap when both green review buttons
        # are visible on this disposable Pixel 6 and Rune owns the foreground.
        def buttons():
            activities = shell("dumpsys", "activity", "activities")
            if not re.search(r"topResumedActivity=.*" + re.escape(APP + "/dev.rune.RuneActivity"), activities):
                return None
            frame = subprocess.check_output([ADB, "-t", transport, "exec-out", "screencap"], timeout=12)
            # During the Activity transition Android can briefly return a
            # partial frame. Wait for a complete RGBA or RGBX buffer.
            if len(frame) < 16:
                return None
            width, height, fmt, _ = struct.unpack_from("<4I", frame)
            if fmt not in (1, 2) or len(frame) != width * height * 4 + 16:
                return None
            def green(y):
                offset = 16 + 4 * (width * y + width // 3)
                r, g, b = frame[offset:offset+3]
                return g > r + 20 and g > b
            bands = "".join("B" if green(y) else "." for y in range(height))
            rows = [str((m.start() + m.end()) // 2) for m in re.finditer("B{65,}", bands)]
            return (str(width // 2), rows[index]) if len(rows) == 2 else None

        shell("input", "tap", *wait(buttons, "Rune review buttons"))
        wait(lambda: not exists(PENDING), "removal of private review file")

    require(shell("getprop", "ro.boot.qemu") == "1", "Emulator required")
    require(not shell("pm", "list", "packages", APP), "Nonempty test sandbox")
    shell("input", "keyevent", "82")
    install("legacy.apk")
    install("tests.apk")
    uid = shell("run-as", APP, "id", "-u")
    legacy("seed")
    install("rune.apk", "-r")
    require(shell("run-as", APP, "id", "-u") == uid, "Android sandbox changed")
    review()
    choose(1)
    require(not exists(WORKSPACE), "Cancel saved data")
    shell("am", "force-stop", APP)
    original = review()
    choose(0)
    saved = json.loads(read(WORKSPACE))
    journal = saved["journal"]
    for field in ("sessions", "weights"):
        require(journal[field] == original["journal"][field], f"Changed {field}")
    require(journal["settings"]["targetWeightKg"] == 74.25, "Target not imported")
    require([entry["uid"] for entry in journal["mood"]["entries"]] == ["rehearsal"], "Mood not imported")
    require([row["amount"] for row in saved["finance"]["transactions"]] == ["-10.25"], "Ledger changed")
    folder = saved["android_import"]["folder"]
    require(re.fullmatch(r"Android-[a-zA-Z0-9]{20}", folder), "Bad vault folder")
    require(read(f"{folder}/Sakina Tasks.md") == original["tasksMarkdown"].strip(), "Tasks changed")
    require(read(f"{folder}/0001 - Example.md") == original["notes"][0]["body"], "Note changed")
    print("Passed consent, cancel, retry, import, journal, ledger and file checks", flush=True)
    shell("am", "force-stop", APP)
    install("legacy.apk", "-r", "-d")
    require(shell("run-as", APP, "id", "-u") == uid, "Rollback lost original app identity")
    legacy("rollback")
    launch("MainActivity")
    require(json.loads(read(WORKSPACE)) == saved, "Rollback modified the Rust workspace")
    print("Original launcher restored. Both stores survived.", flush=True)


def main(directory, abi):
    verify(directory)
    require(SERIAL not in run(ADB, "devices"), f"{SERIAL} is already in use")
    with tempfile.TemporaryDirectory(prefix="SakinaUpgrade_") as temp:
        name = Path(temp).name
        env = dict(os.environ, ANDROID_AVD_HOME=temp)
        run(SDK / "cmdline-tools/latest/bin/avdmanager", "create", "avd", "--name", name,
            "--device", "pixel_6", "--package", f"system-images;android-36;google_apis;{abi}",
            env=env, input=b"no\n")
        with open(Path(temp) / "boot.log", "wb") as log:
            process = subprocess.Popen(
                [SDK / "emulator/emulator", "-avd", name, "-port", str(PORT), "-read-only",
                 "-no-window", "-no-snapshot", "-noaudio", "-gpu", "swiftshader_indirect",
                 "-no-boot-anim"], env=env, stdout=log, stderr=subprocess.STDOUT)
            try:
                def booted():
                    require(process.poll() is None, "Emulator stopped during startup")
                    transport = re.search(rf"^{SERIAL}\s+device\s+.*transport_id:(\d+)",
                                          run(ADB, "devices", "-l"), re.M)
                    if not transport:
                        return None
                    target = transport[1]
                    require(run(ADB, "-s", SERIAL, "emu", "avd", "name").splitlines()[0] == name,
                            "Refusing to use any other AVD")
                    if run(ADB, "-t", target, "shell", "getprop", "sys.boot_completed") == "1":
                        return target
                exercise(directory, wait(booted, "isolated Android 16 emulator", 180))
            finally:
                process.terminate()
                try:
                    process.wait(timeout=15)
                except subprocess.TimeoutExpired:
                    process.kill()
                    process.wait()


if __name__ == "__main__":
    main(Path(sys.argv[1]), sys.argv[2])
