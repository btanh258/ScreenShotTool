"""Verify the packaged Windows tray, its updater, and optionally an idle baseline."""

import argparse
from contextlib import contextmanager
import json
import os
from pathlib import Path
import shutil
import statistics
import subprocess
import tempfile
import time
import uuid

import win32api
import win32con
import win32event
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


def cpu(job):
    times = win32job.QueryInformationJobObject(job, win32job.JobObjectBasicAccountingInformation)
    return (times["TotalUserTime"] + times["TotalKernelTime"]) / 10_000


def memory(job):
    working_set = committed = 0
    processes = process_ids(job)
    for pid in processes:
        try:
            handle = win32api.OpenProcess(win32con.PROCESS_QUERY_INFORMATION | win32con.PROCESS_VM_READ, False, pid)
            try:
                usage = win32process.GetProcessMemoryInfo(handle)
            finally:
                handle.Close()
            working_set += usage["WorkingSetSize"]
            committed += usage["PagefileUsage"]
        except WindowsError:
            if pid in process_ids(job):
                raise
    return len(processes), working_set, committed


def verify_update(binary, rollback=False):
    with temporary_root("sst-native-update-") as folder:
        path, env, ready = prepare(folder, binary)
        valid = binary.read_bytes()
        original = valid + b"ScreenShotTool updater smoke test marker"
        path.write_bytes(original)
        stage = path.parent / (".sst-native-update-" + uuid.uuid4().hex)
        stage.mkdir()
        helper = stage / "helper.exe"
        shutil.copyfile(binary, helper)
        (stage / "replacement.exe").write_bytes(b"invalid executable" if rollback else valid)
        (stage / "target").write_text(path.name, encoding="utf-8")

        with isolated_job() as job, launch(job, path, env) as (running, running_pid):
            wait_for(ready.exists, "original app tray")
            with launch(job, helper, env, "--apply-update", str(running_pid)) as (helper_process, _):
                wait_for((stage / "helper-pid").exists, "updater to start")
                win32api.TerminateProcess(running, 0)
                if win32event.WaitForSingleObject(helper_process, 40_000) != win32event.WAIT_OBJECT_0:
                    raise TimeoutError("The update helper did not finish.")
                assert win32process.GetExitCodeProcess(helper_process) == (1 if rollback else 0)
            if rollback:
                assert path.read_bytes() == original
                wait_for((stage / "ready").exists, "restored app tray")
                assert (stage / "update-failed").is_file()
            else:
                assert path.read_bytes() == valid
                wait_for(lambda: not stage.exists(), "update staging cleanup")
            assert len(process_ids(job)) == 1, "Only the relaunched tray process should remain."


def measure(binary, idle_seconds):
    with temporary_root("sst-native-measure-") as folder:
        path, env, ready = prepare(folder, binary)
        with isolated_job() as job:
            started = time.monotonic()
            samples = []
            with launch(job, path, env):
                def ready_and_sample():
                    samples.append(memory(job))
                    return ready.exists()

                wait_for(ready_and_sample, "tray readiness")
                ready_ms = (time.monotonic() - started) * 1000
                initial_cpu = cpu(job)
                idle_cpu = initial_cpu
                idle_start = time.monotonic()
                steady = []
                while time.monotonic() - idle_start < 1 + idle_seconds:
                    sample = memory(job)
                    samples.append(sample)
                    if time.monotonic() - idle_start >= 1:
                        if not steady:
                            idle_cpu = cpu(job)
                        steady.append(sample)
                    time.sleep(0.025)
                if not steady or not steady[-1][0]:
                    raise RuntimeError("The application did not stay running after the ready signal.")
                return {"size_bytes": binary.stat().st_size, "ready_ms": round(ready_ms, 1),
                        "processes": steady[-1][0], "startup_cpu_ms": round(initial_cpu, 2),
                        "idle_cpu_ms": round(cpu(job) - idle_cpu, 2),
                        "working_set_mib": round(statistics.median(sample[1] for sample in steady) / 2**20, 2),
                        "private_mib": round(statistics.median(sample[2] for sample in steady) / 2**20, 2),
                        "peak_working_set_mib": round(max(sample[1] for sample in samples) / 2**20, 2),
                        "peak_private_mib": round(max(sample[2] for sample in samples) / 2**20, 2)}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--legacy", type=Path)
    parser.add_argument("--samples", type=int, default=3)
    args = parser.parse_args()
    binary = args.binary.resolve(strict=True)
    if args.legacy:
        results = {"legacy": [], "native": []}
        for _ in range(args.samples):
            for name, target in (("legacy", args.legacy.resolve(strict=True)), ("native", binary)):
                results[name].append(measure(target, 3))
        print(json.dumps(results, indent=2))
    else:
        print(json.dumps(measure(binary, 1), indent=2))
        verify_update(binary)
        verify_update(binary, rollback=True)
        print("Native update replaced, restarted, cleaned up, and rolled back a failed launch.")


if __name__ == "__main__":
    main()
