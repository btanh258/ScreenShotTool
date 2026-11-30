"""Run the actual onefile updater and require the replacement tray to become ready."""
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time

import win32api
import win32con
import win32job

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))
import ui_updates


def verify(binary):
    with tempfile.TemporaryDirectory(prefix="sst-restart-") as folder:
        work = Path(folder)
        current = work / "Cài đặt & test" / "ScreenShotTool.exe"
        current.parent.mkdir()
        current.write_bytes(b"old file")
        payload = work / "download.exe"
        shutil.copyfile(binary, payload)
        marker = current.parent / ".sst-update-smoke"
        marker.mkdir()
        config = work / "ScreenShotTool"
        config.mkdir()
        (config / "ScreenShotTool_config.json").write_text('{"capture_hotkey":"Ctrl+Alt+Shift+F11"}')
        env = {
            **os.environ, "APPDATA": folder, "TEMP": folder, "TMP": folder,
            "SCREENSHOTTOOL_UPDATE_ID": marker.name,
            "_PYI_ARCHIVE_FILE": str(current), "_PYI_PARENT_PROCESS_LEVEL": "1",
            "_PYI_APPLICATION_HOME_DIR": str(work / "_MEI-expired"),
        }
        env.pop("PYINSTALLER_RESET_ENVIRONMENT", None)

        # Isolate the launcher, helper and both bootloader processes. Only this
        # test's processes are stopped, including on a DLL error before Python.
        job = win32job.CreateJobObject(None, f"ScreenShotTool-{work.name}")
        try:
            with subprocess.Popen([sys.executable, __file__, "--apply", str(payload), str(current)],
                                  stdin=subprocess.PIPE, cwd=work, env=env) as launcher:
                try:
                    process = win32api.OpenProcess(win32con.PROCESS_SET_QUOTA | win32con.PROCESS_TERMINATE,
                                                   False, launcher.pid)
                    try:
                        win32job.AssignProcessToJobObject(job, process)
                    finally:
                        process.Close()
                    launcher.communicate(b"go", timeout=30)
                    if launcher.returncode:
                        raise RuntimeError("Could not start the update helper")
                    deadline = time.monotonic() + 60
                    while not (marker / "ready").is_file():
                        if time.monotonic() >= deadline:
                            raise RuntimeError("The updated executable did not reach the tray")
                        time.sleep(0.1)
                finally:
                    if launcher.poll() is None:
                        launcher.kill()
                    win32job.TerminateJobObject(job, 0)
                    deadline = time.monotonic() + 10
                    while win32job.QueryInformationJobObject(
                            job, win32job.JobObjectBasicAccountingInformation)["ActiveProcesses"]:
                        if time.monotonic() >= deadline:
                            raise RuntimeError("Test processes did not stop")
                        time.sleep(0.05)
        finally:
            job.Close()
        # Windows can report an empty job just before it releases the image mapping.
        deadline = time.monotonic() + 10
        while True:
            try:
                current.unlink()
                break
            except PermissionError:
                if time.monotonic() >= deadline:
                    raise
                time.sleep(0.1)
        print("The replaced onefile EXE reached its Tk/tray ready signal on the first launch.")


if __name__ == "__main__":
    if sys.argv[1] == "--apply":
        if sys.stdin.buffer.read() != b"go" or not ui_updates.apply_update(sys.argv[2], sys.argv[3]):
            sys.exit(1)
    else:
        verify(Path(sys.argv[1]).resolve(strict=True))
