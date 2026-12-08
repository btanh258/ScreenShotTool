"""Exercise the frozen Python installer's startup and data handoff on Windows."""

import argparse
import json
from pathlib import Path

import win32event
import win32gui
import win32process

from verify_rust_update import PNG, tray_window
from windows_smoke import isolated_job, launch, prepare, temporary_root, wait_for


CONFIG = "ScreenShotTool_config.json"
HISTORY = Path("history") / "20260318-120000-000.png"
SETTINGS = {
    "capture_hotkey": "Ctrl+Alt+Shift+F11",
    "editor_hotkeys": {"custom_key": "F11"},
    "unknown_plugin_settings": {"flags": [True, 17]},
}


def exercise(binary, conflict=False):
    with temporary_root("sst-python-handoff-") as folder:
        path, env, ready = prepare(folder, binary)
        original = ready.parent / "previous" / "_internal"
        history = original / HISTORY
        history.parent.mkdir(parents=True)
        history.write_bytes(PNG)
        preferences = json.dumps(SETTINGS, ensure_ascii=False).encode("utf-8-sig")
        (original / CONFIG).write_bytes(preferences)
        neighbor = path.parent / "notes.txt"
        neighbor.write_bytes(b"independent file")
        destination = path.parent
        primary_config = b'{"theme":"light","color":"#123456"}'
        if conflict:
            (path.parent / CONFIG).write_bytes(primary_config)
            destination = path.parent / "ScreenShotTool-legacy-data-smoke"

        with isolated_job() as job, launch(job, path, env) as (_, pid):
            wait_for(ready.is_file, "the Rust tray to acknowledge the Python installer")
            assert tray_window(pid), "The legacy installer was acknowledged before tray startup."
            assert (destination / CONFIG).read_bytes() == preferences
            assert (destination / HISTORY).read_bytes() == PNG
            assert neighbor.read_bytes() == b"independent file"
            if conflict:
                assert (path.parent / CONFIG).read_bytes() == primary_config


def reject_failed_migration(binary):
    with temporary_root("sst-python-handoff-failure-") as folder:
        path, env, ready = prepare(folder, binary)
        original = ready.parent / "previous" / "_internal"
        old_config = original / CONFIG
        old_config.mkdir(parents=True)
        with isolated_job() as job, launch(job, path, env) as (process, _):
            assert win32event.WaitForSingleObject(process, 10_000) == win32event.WAIT_OBJECT_0
            assert win32process.GetExitCodeProcess(process) != 0
            assert not ready.exists(), "The old installer would delete its backup after a migration error."
            assert old_config.is_dir()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--skip-no-tray", action="store_true")
    args = parser.parse_args()
    binary = args.binary.resolve(strict=True)
    reject_failed_migration(binary)
    print("A Python migration error exited before acknowledging the legacy installer.")
    if args.skip_no_tray and not win32gui.FindWindow("Shell_TrayWnd", None):
        print("Skipping the Python handoff smoke test because the Explorer taskbar is unavailable.")
        return
    exercise(binary)
    exercise(binary, conflict=True)
    print("Python installer readiness, portable settings, capture history and recovery copy verified.")


if __name__ == "__main__":
    main()
