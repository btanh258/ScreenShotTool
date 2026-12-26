"""Exercise update and rollback with a packaged Rust build on a Windows desktop."""

import argparse
import base64
import hashlib
import json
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
from pywintypes import error as Win32Error
from winerror import ERROR_INVALID_WINDOW_HANDLE

from windows_smoke import isolated_job, launch, prepare, process_ids, temporary_root, wait_for


TRAY_CLASS = "ScreenShotTool.Rust.Tray"
REPLACEMENT_MARKER = ".test-replacement-ran"
PNG = base64.b64decode(
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGMQn3gSAAI0AXJkpbCDAAAAAElFTkSuQmCC"
)


def failing_executable(folder, binary):
    # This replacement has the right architecture, subsystem and version resource,
    # so the helper installs it and then observes its exit before the tray is ready.
    source = folder / "exit_before_tray.rs"
    source.write_text(
        '#![windows_subsystem = "windows"]\n'
        'fn main() {\n'
        '    let exe = std::env::current_exe().unwrap();\n'
        f'    std::fs::write(exe.with_file_name("{REPLACEMENT_MARKER}"), b"started").unwrap();\n'
        '}\n',
        encoding="utf-8",
    )
    replacement = folder / "unready.exe"
    subprocess.run(["rustc", str(source), "-o", str(replacement)], check=True)
    resource_type = win32con.RT_VERSION
    loaded = win32api.LoadLibraryEx(str(binary), 0, win32con.LOAD_LIBRARY_AS_DATAFILE)
    try:
        update = win32api.BeginUpdateResource(str(replacement), False)
        try:
            for name in win32api.EnumResourceNames(loaded, resource_type):
                for language in win32api.EnumResourceLanguages(loaded, resource_type, name):
                    data = win32api.LoadResource(loaded, resource_type, name, language)
                    win32api.UpdateResource(update, resource_type, name, data, language)
        except BaseException:
            win32api.EndUpdateResource(update, True)
            raise
        win32api.EndUpdateResource(update, False)
    finally:
        win32api.FreeLibrary(loaded)
    return replacement.read_bytes()


def tray_window(pid):
    matches = []

    def collect(hwnd, _):
        try:
            is_tray = (win32process.GetWindowThreadProcessId(hwnd)[1] == pid
                       and win32gui.GetClassName(hwnd) == TRAY_CLASS)
        except Win32Error as error:
            if error.winerror != ERROR_INVALID_WINDOW_HANDLE:
                raise
            return True
        if is_tray:
            matches.append(hwnd)
        return True

    win32gui.EnumWindows(collect, None)
    return next(iter(matches), None)


def verify_update(binary, rollback=False):
    with temporary_root("sst-rust-transaction-") as folder:
        path, env, unused_marker = prepare(folder, binary)
        unused_marker.parent.rmdir()
        env.pop("SCREENSHOTTOOL_UPDATE_ID", None)
        target = path.with_name("Công cụ chụp màn hình.exe")
        path.rename(target)
        valid = binary.read_bytes()
        original = valid + b"ScreenShotTool Rust updater smoke test marker"
        target.write_bytes(original)
        portable = target.parent / "ScreenShotTool_config.json"
        appdata = Path(env["APPDATA"]) / "ScreenShotTool" / portable.name
        portable.write_text('{"capture_hotkey":"Ctrl+Alt+Shift+F11","theme":"dark"}', encoding="utf-8")
        neighboring = target.parent / "notes.txt"
        neighboring.write_text("Neighboring file", encoding="utf-8")
        preserved = {path: path.read_bytes() for path in (portable, appdata, neighboring)}
        for config in (portable, appdata):
            history = config.parent / "history" / "20260318-120000-000.png"
            history.parent.mkdir()
            history.write_bytes(PNG)
            preserved[history] = PNG

        stage = target.parent / (".sst-rust-update-" + uuid.uuid4().hex)
        stage.mkdir()
        helper = stage / "helper.exe"
        shutil.copyfile(binary, helper)
        payload = failing_executable(folder, binary) if rollback else valid
        (stage / "replacement.exe").write_bytes(payload)
        version = win32api.GetFileVersionInfo(str(binary), "\\")
        version_ms, version_ls = version["FileVersionMS"], version["FileVersionLS"]
        (stage / "manifest.json").write_text(json.dumps({
            "target": target.name,
            "version": f"{version_ms >> 16}.{version_ms & 0xFFFF}.{version_ls >> 16}",
            "size": len(payload),
            "sha256": hashlib.sha256(payload).hexdigest(),
        }), encoding="utf-8")

        with isolated_job() as job, launch(job, target, env) as (_, running_pid):
            wait_for(lambda: tray_window(running_pid), "the original tray")
            if not rollback:
                # A helper that cannot verify the caller must never ask the app to close.
                with launch(job, helper, env, "--apply-update", str(os.getpid())) as (process, _):
                    assert win32event.WaitForSingleObject(process, 8_000) == win32event.WAIT_OBJECT_0
                    assert win32process.GetExitCodeProcess(process) != 0
                assert not (stage / "helper-pid").exists(), "invalid parent acknowledged"
                assert tray_window(running_pid) and target.read_bytes() == original
            with launch(job, helper, env, "--apply-update", str(running_pid)) as (process, _):
                wait_for((stage / "helper-pid").is_file, "the verified update helper")
                win32gui.PostMessage(tray_window(running_pid), win32con.WM_CLOSE, 0, 0)
                if win32event.WaitForSingleObject(process, 40_000) != win32event.WAIT_OBJECT_0:
                    raise TimeoutError("The update helper did not exit.")
                status = win32process.GetExitCodeProcess(process)
                assert status == int(rollback), f"Unexpected helper exit code {status}"
            wait_for(lambda: not stage.exists(), "staging cleanup")
            (relaunched,) = process_ids(job)
            assert relaunched != running_pid and tray_window(relaunched), "The tray did not relaunch."
            assert target.read_bytes() == (original if rollback else valid)
            if rollback:
                marker = target.parent / REPLACEMENT_MARKER
                assert marker.is_file() and marker.read_bytes() == b"started", "The replacement never ran."
            for path, expected in preserved.items():
                assert path.read_bytes() == expected, f"The updater changed {path.name}."


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--skip-no-tray", action="store_true",
                        help="skip on runners without an Explorer taskbar")
    args = parser.parse_args()
    binary = args.binary.resolve(strict=True)
    if args.skip_no_tray and not win32gui.FindWindow("Shell_TrayWnd", None):
        print("Skipping the updater smoke test because the Explorer taskbar is unavailable.")
        return
    verify_update(binary)
    print("Update installed, relaunched and cleaned up. Settings, histories and neighboring file preserved.")
    verify_update(binary, rollback=True)
    print("Failure before tray startup restored the original executable and preserved the same files.")


if __name__ == "__main__":
    main()
