"""Verify the development APK can launch Rune without replacing either Daybook app."""

import pathlib
import subprocess
import sys
import zipfile


def verify(apk: pathlib.Path, tools: pathlib.Path, abi: str, mode: str = "") -> None:
    subprocess.run([tools / "apksigner", "verify", apk], check=True)
    subprocess.run([tools / "zipalign", "-c", "-P", "16", "4", apk], check=True)
    manifest = subprocess.check_output([tools / "aapt2", "dump", "badging", apk], text=True)
    package_id = "io.abbasi.sakina.rune.dev" + (".sandbox" if mode == "--timer-tests" else "")
    for field in (
        f"package: name='{package_id}'",
        "uses-permission: name='android.permission.POST_NOTIFICATIONS'",
        "uses-permission: name='android.permission.READ_CALENDAR'",
        "uses-permission: name='android.permission.RECEIVE_BOOT_COMPLETED'",
        "uses-permission: name='android.permission.USE_EXACT_ALARM'",
        "provides-component:'app-widget'",
        "launchable-activity: name='dev.rune.RuneActivity'",
        "minSdkVersion:'36'",
        "targetSdkVersion:'36'",
    ):
        if field not in manifest:
            raise SystemExit(f"APK failed manifest check for {field}")
    if "android.permission.WRITE_CALENDAR" in manifest:
        raise SystemExit("Calendar access must stay read-only")
    library = f"lib/{abi}/libsakina_app.so"
    with zipfile.ZipFile(apk) as package:
        libraries = [s for s in package.namelist() if s.endswith("/libsakina_app.so")]
        if libraries != [library]:
            raise SystemExit(f"Expected only {library}, found {libraries}")
        with package.open(library) as stream:
            header = stream.read(20)
        if header[:6] != b"\x7fELF\x02\x01" or int.from_bytes(header[18:20], "little") != {
            "arm64-v8a": 183,
            "x86_64": 62,
        }[abi]:
            raise SystemExit(f"Unexpected ELF header for {abi}")
    print(f"Verified {apk}")


if __name__ == "__main__":
    verify(pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2]), sys.argv[3], *sys.argv[4:])
