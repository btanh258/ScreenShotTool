"""Verify that the managed release bridge installs the standalone Rust EXE."""

import argparse
import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import uuid

import win32api
import win32con
import win32event
import win32gui
import win32process

from verify_rust_update import PNG, tray_window
from windows_smoke import isolated_job, launch, prepare, process_ids, temporary_root, wait_for


def verify_download(bridge, rust, legacy, destination):
    verifier = Path(__file__).with_name("verify_native_bridge.ps1")
    powershell = Path(os.environ["WINDIR"]) / "System32/WindowsPowerShell/v1.0/powershell.exe"
    command = [str(powershell), "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass",
               "-File", str(verifier), "-Bridge", str(bridge), "-RustExe", str(rust)]
    if legacy:
        command += ["-Legacy", str(legacy), "-Destination", str(destination)]
    environment = {key: value for key, value in os.environ.items() if key.upper() != "PSMODULEPATH"}
    subprocess.run(command, check=True, env=environment)


def verify_migration(bridge, rust, legacy, rollback=False):
    with temporary_root("sst-native-to-rust-") as folder:
        initial, env, old_ready = prepare(folder, legacy)
        target = initial.with_name("Công cụ chụp màn hình.exe")
        initial.rename(target)
        portable = target.parent / "ScreenShotTool_config.json"
        portable.write_text('{"capture_hotkey":"Ctrl+Alt+Shift+F11","theme":"dark",'
                            '"legacy_unused_data":{"user_value":123}}', encoding="utf-8-sig")
        appdata = Path(env["APPDATA"]) / "ScreenShotTool" / portable.name
        neighboring = target.parent / "notes.txt"
        neighboring.write_text("Neighboring file", encoding="utf-8")
        preserved = {path: path.read_bytes() for path in (portable, appdata, neighboring)}
        for config in (portable, appdata):
            history = config.parent / "history" / "20260318-120000-000.png"
            history.parent.mkdir()
            history.write_bytes(PNG)
            preserved[history] = PNG

        stage = target.parent / (".sst-native-update-" + uuid.uuid4().hex)
        stage.mkdir()
        helper = stage / "helper.exe"
        shutil.copyfile(legacy, helper)
        replacement = stage / "replacement.exe"
        if rollback:
            shutil.copyfile(bridge, replacement)
        else:
            verify_download(bridge, rust, legacy, replacement)
        (stage / "target").write_text(target.name, encoding="utf-8")
        if rollback:
            # Refuse Ready after the bridge has launched Rust to exercise the real legacy rollback.
            (stage / "rust-ready").write_bytes(b"0")

        def running_rust(job):
            return next((pid for pid in process_ids(job) if tray_window(pid)), None)

        with isolated_job() as job, launch(job, target, env) as (running, running_pid):
            wait_for(old_ready.is_file, "the installed legacy tray")
            old_ready.unlink()
            old_ready.parent.rmdir()
            env.pop("SCREENSHOTTOOL_UPDATE_ID", None)
            with launch(job, helper, env, "--apply-update", str(running_pid)) as (process, _):
                wait_for((stage / "helper-pid").is_file, "the authentic updater helper")
                win32api.TerminateProcess(running, 0)
                wait_for(lambda: running_rust(job), "the packaged Rust tray from the bridge", timeout=15)
                assert target.read_bytes() == rust.read_bytes(), "The installed bytes differ from the Rust release."
                if win32event.WaitForSingleObject(process, 40_000) != win32event.WAIT_OBJECT_0:
                    raise TimeoutError("The legacy helper did not exit.")
                status = win32process.GetExitCodeProcess(process)
                assert status == int(rollback), f"Unexpected legacy helper exit code {status}"
            if rollback:
                wait_for((stage / "ready").exists, "the restored legacy tray")
                assert target.read_bytes() == legacy.read_bytes()
            else:
                wait_for(lambda: not stage.exists(), "native migration staging cleanup")
                (updated,) = process_ids(job)
                hwnd = tray_window(updated)
                assert updated != running_pid and hwnd, "The Rust tray did not relaunch."
                win32gui.PostMessage(hwnd, win32con.WM_CLOSE, 0, 0)
                wait_for(lambda: not process_ids(job), "closing the updated Rust tray")
                with launch(job, target, env) as (_, fresh_pid):
                    wait_for(lambda: tray_window(fresh_pid), "the installed Rust tray on a second launch")
                assert hashlib.sha256(target.read_bytes()).digest() == hashlib.sha256(rust.read_bytes()).digest()
            for path, expected in preserved.items():
                assert path.read_bytes() == expected, f"Migration changed {path}."


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("bridge", type=Path)
    parser.add_argument("rust", type=Path)
    parser.add_argument("--legacy", type=Path, help="authentic installed native release executable")
    parser.add_argument("--skip-no-tray", action="store_true",
                        help="skip the desktop transaction on runners without an Explorer taskbar")
    args = parser.parse_args()
    bridge = args.bridge.resolve(strict=True)
    rust = args.rust.resolve(strict=True)
    verify_download(bridge, rust, None, None)
    if args.legacy is None:
        return
    if args.skip_no_tray and not win32gui.FindWindow("Shell_TrayWnd", None):
        print("Explorer is unavailable. Verified bridge identity and embedded Rust payload.")
        return
    legacy = args.legacy.resolve(strict=True)
    verify_migration(bridge, rust, legacy)
    print("Authentic native updater installed the exact Rust EXE. Settings, history, and second launch verified.")
    verify_migration(bridge, rust, legacy, rollback=True)
    print("A failed Rust readiness signal restored the authentic legacy EXE and preserved user files.")


if __name__ == "__main__":
    main()
