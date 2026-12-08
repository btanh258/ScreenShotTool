"""Isolated Windows processes and fixtures used by the Rust updater smoke test."""

from contextlib import contextmanager
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import time
import uuid

import win32api
import win32job
import win32process
from pywintypes import error as WindowsError


@contextmanager
def temporary_root(prefix):
    temporary = tempfile.TemporaryDirectory(prefix=prefix)
    try:
        yield Path(temporary.name)
    finally:
        def cleanup():
            try:
                temporary.cleanup()
                return True
            except PermissionError:
                # The job reports exit before Windows releases every executable mapping.
                return False

        wait_for(cleanup, "temporary files to unlock", timeout=10)


@contextmanager
def isolated_job():
    job = win32job.CreateJobObject(None, f"ScreenShotTool-test-{uuid.uuid4().hex}")
    try:
        yield job
    finally:
        win32job.TerminateJobObject(job, 0)
        try:
            wait_for(lambda: not process_ids(job), "Windows job cleanup", timeout=10)
        finally:
            job.Close()


@contextmanager
def launch(job, binary, env, *args):
    command_line = subprocess.list2cmdline([str(binary), *args])
    process, thread, pid, _ = win32process.CreateProcess(
        str(binary), command_line, None, None, False, win32process.CREATE_SUSPENDED,
        env, str(binary.parent), win32process.STARTUPINFO(),
    )
    try:
        try:
            win32job.AssignProcessToJobObject(job, process)
        except WindowsError:
            win32api.TerminateProcess(process, 1)
            raise
        win32process.ResumeThread(thread)
        yield process, pid
    finally:
        thread.Close()
        process.Close()


def prepare(folder, binary):
    install = folder / "Cài đặt & test"
    install.mkdir()
    path = install / binary.name
    shutil.copyfile(binary, path)
    config_dir = folder / "appdata" / "ScreenShotTool"
    config_dir.mkdir(parents=True)
    config = config_dir / "ScreenShotTool_config.json"
    config.write_text('{"capture_hotkey":"Ctrl+Alt+Shift+F11", "theme":"light"}', encoding="utf-8-sig")
    temp = folder / "temp"
    temp.mkdir()
    marker = install / ".sst-update-smoke"
    marker.mkdir()
    env = {**os.environ, "APPDATA": str(config_dir.parent), "LOCALAPPDATA": str(folder / "localappdata"),
           "TEMP": str(temp), "TMP": str(temp), "SCREENSHOTTOOL_UPDATE_ID": marker.name}
    return path, env, marker / "ready"


def wait_for(condition, message, timeout=35):
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        if condition():
            return
        time.sleep(0.02)
    raise TimeoutError(f"Timed out waiting for {message}.")


def process_ids(job):
    return win32job.QueryInformationJobObject(job, win32job.JobObjectBasicProcessIdList)
