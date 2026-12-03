"""Exercise the released Python updater with candidate native release assets on Windows."""

import argparse
from hashlib import file_digest
import json
import logging
import marshal
import os
from pathlib import Path
import shutil
import struct
import sys
import tempfile
from types import CodeType, FunctionType, SimpleNamespace
import uuid
import zipfile
import zlib

from PyInstaller.archive.readers import CArchiveReader
import win32api
import win32con
import win32event
import win32process
from pywintypes import error as WindowsError

from verify_native import isolated_job, launch, process_ids, temporary_root, wait_for


NAME = "ScreenShotTool.exe"
NATIVE = "ScreenShotTool-native.exe"
CONFIG = "ScreenShotTool_config.json"
HOTKEY = "Ctrl+Alt+Shift+F11"
HISTORY = "20260621-083011-000000.png"
PREFERENCES = {
    "capture_hotkey": HOTKEY, "theme": "dark", "color": "#8A31DE", "width": 17,
    "editor_hotkeys": {"undo": "Ctrl+Shift+F5", "redo": "Ctrl+Shift+F6",
                       "delete": "F7", "edit_text": "Double-click"},
}


def sha256(path):
    with path.open("rb") as stream:
        return file_digest(stream, "sha256").hexdigest()


def clear_legacy_ready(path):
    # The published Python app creates the file before closing its Windows handle.
    def remove_when_unlocked():
        try:
            path.unlink(missing_ok=True)
        except PermissionError:
            return False
        return True

    wait_for(remove_when_unlocked, "the released Python tray to close its readiness marker", timeout=10)


def sample_png():
    """A stable, valid one-pixel history item with no imaging dependency."""
    def chunk(tag, data):
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data))

    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", 1, 1, 8, 2, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(b"\0\x8a\x31\xde")) + chunk(b"IEND", b""))


def fixture_release(release, tag, path):
    assets = [release / name for name in (NAME, f"ScreenShotTool-{tag}.zip", NATIVE)]
    path.write_text(json.dumps({
        "tag_name": tag, "html_url": path.as_uri(),
        "assets": [{"name": asset.name, "browser_download_url": asset.as_uri(),
                    "size": asset.stat().st_size} for asset in assets],
    }), encoding="utf-8")
    return path.as_uri()


def extracted_updater(executable):
    archive = CArchiveReader(str(executable))
    reader = archive.open_embedded_archive("PYZ.pyz")
    module = {"__name__": "ui_updates"}
    exec(reader.extract("ui_updates"), module)
    app = marshal.loads(archive.extract("ScreenShotTool"))
    install = next(code for code in app.co_consts
                   if isinstance(code, CodeType) and code.co_name == "_install_update")
    return SimpleNamespace(**module), install


def apply_frozen_worker(current, url, owner, outcome):
    # Emulate the released app's menu confirmation, preserving the frozen entry
    # point, asset selection and download code, and the unmodified swap scripts.
    updater, install = extracted_updater(current)
    namespace = updater.apply_update.__globals__
    namespace["RELEASES_API"] = url
    namespace["os"] = type("LegacyOwner", (), {
        "getpid": staticmethod(lambda: owner),
        "__getattr__": lambda self, name: getattr(os, name),
    })()
    before = sys.executable
    sys.executable = str(current)
    sys.frozen = True
    try:
        release, reason = updater.fetch_latest_release_detailed()
        if reason != "ok" or not updater.is_newer(release["tag"], "1.4.6"):
            raise RuntimeError(f"The frozen updater rejected the release fixture ({reason}).")

        def report_failure(_title, message, **_):
            raise RuntimeError(message)

        values = {
            "ui_updates": updater, "sys": sys, "os": os,
            "tempfile": tempfile, "logging": logging,
            "APP_NAME": "ScreenShotTool",
            "messagebox": SimpleNamespace(showerror=report_failure, showinfo=report_failure),
        }
        confirmed = FunctionType(install, values, argdefs=(None, None, False))
        root = SimpleNamespace(after=lambda _, action: action())
        icon = SimpleNamespace(notify=lambda *_: None)
        requested = []

        def download(asset_url, destination):
            requested.append(asset_url)
            return updater.download_asset(asset_url, destination)

        confirmed(root, icon, release, release["tag"], lambda: outcome.write_text(requested[0]), downloader=download)
        if not outcome.exists():
            raise RuntimeError("The frozen installer did not execute the confirmed update.")
    finally:
        sys.executable = before
        del sys.frozen


def process_ready(log, text):
    try:
        return text in log.read_text(encoding="utf-8", errors="replace")
    except FileNotFoundError:
        return False


def signal_owner_exit(job, current, owner):
    # PyInstaller onefile has a parent bootloader and a child. Stop the child
    # first so that the bootloader normally cleans its extraction directory.
    for pid in process_ids(job):
        if pid == owner:
            continue
        try:
            rights = win32con.PROCESS_TERMINATE | win32con.PROCESS_QUERY_INFORMATION | win32con.PROCESS_VM_READ
            handle = win32api.OpenProcess(rights, False, pid)
        except WindowsError:
            continue
        try:
            if Path(win32process.GetModuleFileNameEx(handle, 0)) == current:
                win32api.TerminateProcess(handle, 0)
        except WindowsError:
            continue
        finally:
            handle.Close()


def seed_data(path, preferences=None, pixel=None):
    path.mkdir(parents=True, exist_ok=True)
    config = path / CONFIG
    config.write_text(json.dumps(PREFERENCES if preferences is None else preferences, indent=2), encoding="utf-8-sig")
    history = path / "history" / HISTORY
    history.parent.mkdir()
    history.write_bytes(sample_png() if pixel is None else pixel)
    return config.read_bytes(), history.read_bytes()


def verify_settings(data, config, history):
    if (data / CONFIG).read_bytes() != config:
        raise RuntimeError(f"Legacy preferences changed during migration: {data}.")
    if (data / "history" / HISTORY).read_bytes() != history:
        raise RuntimeError(f"Legacy capture history changed during migration: {data}.")


def verify_future_update(job, target, env, next_native, data, config, history):
    active = process_ids(job)
    if len(active) != 1:
        raise RuntimeError("Expected one native process to hand over its installed executable.")
    owner_id = active[0]
    stage = target.parent / (".sst-native-update-" + uuid.uuid4().hex)
    stage.mkdir()
    helper = stage / "helper.exe"
    shutil.copyfile(target, helper)
    shutil.copyfile(next_native, stage / "replacement.exe")
    (stage / "target").write_text(target.name, encoding="ascii")
    with launch(job, helper, env, "--apply-update", str(owner_id)) as (process, _):
        wait_for((stage / "helper-pid").is_file, "native updater worker")
        owner = win32api.OpenProcess(win32con.PROCESS_TERMINATE, False, owner_id)
        try:
            win32api.TerminateProcess(owner, 0)
        finally:
            owner.Close()
        if win32event.WaitForSingleObject(process, 45_000) != win32event.WAIT_OBJECT_0:
            raise TimeoutError("The subsequent native update worker did not finish.")
        if win32process.GetExitCodeProcess(process):
            raise RuntimeError("The subsequent native update failed.")
    wait_for(lambda: not stage.exists(), "subsequent native update cleanup")
    if sha256(target) != sha256(next_native):
        raise RuntimeError("The subsequent native build was not installed under the legacy executable name.")
    verify_settings(data, config, history)


def verify_migration(release, archive, tag, portable, next_native, conflict=False):
    with temporary_root("sst-legacy-migration-") as work:
        install = work / "Cài đặt & test"
        onedir = archive.suffix.lower() == ".zip"
        if onedir:
            with zipfile.ZipFile(archive) as bundled:
                bundled.extractall(work)
            (work / "ScreenShotTool").rename(install)
        else:
            install.mkdir()
            shutil.copyfile(archive, install / NAME)
        current = install / NAME
        if portable and not onedir:
            raise ValueError("Portable _internal migration applies to the onedir package.")
        original = sha256(current)
        native = sha256(release / NATIVE)
        sentinel = install / "user-note.txt"
        sentinel.write_text("preserve this unrelated file")
        appdata = work / "roaming"
        source = install / "_internal" if portable else appdata / "ScreenShotTool"
        destination = install if portable else source
        config, history = seed_data(source)
        expected_shortcut = HOTKEY
        if conflict:
            expected_shortcut = "Ctrl+Alt+Shift+F12"
            root_preferences = {**PREFERENCES, "capture_hotkey": expected_shortcut, "color": "#1369D1"}
            primary_config, primary_history = seed_data(destination, root_preferences, sample_png() + b"root")
        temp = work / "temp"
        temp.mkdir()
        marker = install / ".sst-update-smoke"
        marker.mkdir()
        ready = marker / "ready"
        env = {**os.environ, "APPDATA": str(appdata), "LOCALAPPDATA": str(work / "local"),
               "TEMP": str(temp), "TMP": str(temp), "SCREENSHOTTOOL_UPDATE_ID": marker.name}
        for key in ("_PYI_ARCHIVE_FILE", "_PYI_PARENT_PROCESS_LEVEL", "_PYI_APPLICATION_HOME_DIR",
                    "PYINSTALLER_RESET_ENVIRONMENT"):
            env.pop(key, None)

        url = fixture_release(release, tag, work / "release.json")
        with isolated_job() as job:
            with launch(job, current, env) as (old, old_id):
                wait_for(ready.is_file, "the released Python tray", timeout=60)
                clear_legacy_ready(ready)
                outcome = work / "legacy-helper-started"
                with launch(job, Path(sys.executable), env, __file__, "--worker", str(current),
                            url, str(old_id), str(outcome)) as (worker, _):
                    wait_for(lambda: win32event.WaitForSingleObject(worker, 0) == win32event.WAIT_OBJECT_0,
                             "the frozen updater to download and stage the replacement")
                    if win32process.GetExitCodeProcess(worker) or not outcome.is_file():
                        raise RuntimeError("The frozen update entry point did not start the swap helper.")
                asset = f"ScreenShotTool-{tag}.zip" if onedir else NAME
                requested = outcome.read_text()
                if requested != (release / asset).as_uri():
                    raise RuntimeError(f"The frozen updater requested {requested}, expected {asset}.")
                if not current.is_file() or sha256(current) != original:
                    raise RuntimeError("The swap helper replaced the executable before the old process exited.")
                signal_owner_exit(job, current, old_id)
                if win32event.WaitForSingleObject(old, 5000) != win32event.WAIT_OBJECT_0:
                    win32api.TerminateProcess(old, 0)
                    win32event.WaitForSingleObject(old, 5000)
            log = destination / "ScreenShotTool.log"
            wait_for(lambda: process_ready(log, "native v" + tag.removeprefix("v")) and
                     process_ready(log, expected_shortcut), "native tray and preserved capture shortcut", timeout=65)
            if onedir:
                wait_for(lambda: not any(p != marker for p in install.glob(".sst-update-*")),
                         "frozen folder helper cleanup")
            else:
                wait_for(ready.is_file, "the native first-launch readiness signal")
            wait_for(lambda: len(process_ids(job)) == 1, "only the migrated native tray to remain")
            if sha256(current) != native or sentinel.read_text() != "preserve this unrelated file":
                raise RuntimeError("The legacy update lost the destination executable or a neighboring file.")
            if conflict:
                recovered, = install.glob("ScreenShotTool-legacy-data-*")
                verify_settings(recovered, config, history)
                config, history = primary_config, primary_history
            verify_settings(destination, config, history)
            if next_native:
                verify_future_update(job, current, env, next_native, destination, config, history)
            flavor = "onedir portable" if portable else "onedir" if onedir else "onefile"
            if conflict:
                flavor += " (conflicting portable data)"
            print(f"Released {flavor} -> {tag} native: native tray, same executable path, shortcut, settings, history.")


def main():
    if sys.argv[1:2] == ["--worker"]:
        current, url, owner, outcome = sys.argv[2:]
        apply_frozen_worker(Path(current), url, int(owner), Path(outcome))
        return
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("release", type=Path)
    parser.add_argument("--tag", default="v1.5.1")
    parser.add_argument("--onefile", type=Path, required=True)
    parser.add_argument("--onedir", type=Path, required=True)
    parser.add_argument("--next-native", type=Path)
    args = parser.parse_args()
    release = args.release.resolve(strict=True)
    if sha256(release / NAME) != sha256(release / NATIVE):
        raise ValueError("The onefile update alias and the canonical native executable differ.")
    cases = ((args.onefile, False, False), (args.onedir, False, False),
             (args.onedir, True, False), (args.onedir, True, True))
    for archive, portable, conflict in cases:
        verify_migration(release, archive.resolve(strict=True), args.tag, portable, args.next_native, conflict)
    if args.next_native:
        print("Subsequent native update replaced and restarted all migrated test installations.")


if __name__ == "__main__":
    main()
