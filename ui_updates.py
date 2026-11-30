"""Check GitHub for a newer release, and install it.

Kept separate from the application module so it can be tested without Tk, and so
the network call is a single, easy-to-stub function. The app itself is a tray
utility that may run for days, which is why this is opt-in from the menu rather
than a request at startup: a silent outbound connection on every launch is
something a local screenshot tool should not do without being asked.
"""
import json
import logging
import os
import re
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import threading
import urllib.error
import urllib.request
import zipfile

log = logging.getLogger(__name__)

RELEASES_API = "https://api.github.com/repos/btanh258/ScreenShotTool/releases/latest"
TIMEOUT_SECONDS = 8
# A release binary is ~70 MB, so the download gets its own, much longer budget:
# TIMEOUT_SECONDS is per socket operation and would abort a slow but healthy
# transfer when the user is on a poor connection.
DOWNLOAD_TIMEOUT_SECONDS = 60
USER_AGENT = "ScreenShotTool-update-check"

# Name of the packaged binary inside a release.
UPDATE_ASSET_NAME = "ScreenShotTool.exe"
# Onedir builds ship as a zip named ScreenShotTool-<version>.zip.
UPDATE_ZIP_SUFFIX = ".zip"


def is_onefile_build():
    """True when the running build is the single-file exe.

    A onefile build extracts its libraries to a %TEMP%\\_MEI* folder on every
    launch, so its own folder never holds an ``_internal`` directory; an
    onedir build always has one next to the exe. Running from source counts
    as not-onefile: there is nothing frozen to replace either way.
    """
    if not getattr(sys, "frozen", False):
        return False
    app_dir = os.path.dirname(os.path.abspath(sys.executable))
    return not os.path.isdir(os.path.join(app_dir, "_internal"))


def pick_update_asset(release):
    """Download URL of the update payload for this build, or None.

    Onedir builds take the zip (the whole app folder); onefile builds take
    the exe, which is also the bridge that lets an old onefile install reach
    a release that only ships the zip. Falls back to any asset ending in
    .exe so a renamed binary still updates, and never raises: an unusable
    release just means no in-app update.
    """
    if not is_onefile_build():
        zip_url = pick_update_zip(release)
        if zip_url:
            return zip_url
    if not isinstance(release, dict):
        return None
    fallback = None
    for asset in release.get("assets") or []:
        if not isinstance(asset, dict):
            continue
        url = asset.get("url") or ""
        if not url:
            continue
        name = (asset.get("name") or "").lower()
        if name == UPDATE_ASSET_NAME.lower():
            return url
        if fallback is None and name.endswith(".exe"):
            fallback = url
    # A onefile build on a release that ships only the zip can still install
    # it (it swaps to the onedir layout); it just prefers the exe bridge.
    return fallback or pick_update_zip(release)


def pick_update_zip(release):
    """Download URL of the onedir zip inside ``release``, or None."""
    if not isinstance(release, dict):
        return None
    for asset in release.get("assets") or []:
        if not isinstance(asset, dict):
            continue
        url = asset.get("url") or ""
        name = (asset.get("name") or "").lower()
        if url and name.endswith(UPDATE_ZIP_SUFFIX) and "screenshottool" in name:
            return url
    return None


def parse_version(text):
    """Turn "v1.2.3" or "1.2.3" into a comparable tuple; None if unparseable."""
    if not isinstance(text, str):
        return None
    cleaned = text.strip().lstrip("vV")
    if not cleaned:
        return None
    parts = []
    for chunk in cleaned.split("."):
        # Keep only the leading digits so "3-beta" still compares as 3.
        digits = ""
        for char in chunk:
            if char.isdigit():
                digits += char
            else:
                break
        if not digits:
            return None
        parts.append(int(digits))
    while len(parts) < 3:
        parts.append(0)
    return tuple(parts[:3])


def is_newer(latest, current):
    """True when ``latest`` is a higher version than ``current``."""
    parsed_latest = parse_version(latest)
    parsed_current = parse_version(current)
    if parsed_latest is None or parsed_current is None:
        return False
    return parsed_latest > parsed_current


def fetch_latest_release(timeout=TIMEOUT_SECONDS):
    """Return the newest release's metadata, or None when it cannot be read.

    Every failure mode (offline, rate limited, malformed JSON, a repository that
    moved) resolves to None: an update check must never be the reason the app
    shows an error or crashes.
    """
    release, _reason = fetch_latest_release_detailed(timeout)
    return release


def fetch_latest_release_detailed(timeout=TIMEOUT_SECONDS):
    """Like :func:`fetch_latest_release`, but also says *why* it failed.

    Returns ``(release_or_None, reason)``, where reason is one of "ok",
    "not-found", "rate-limited", "offline" or "error". The caller needs the
    distinction to avoid telling the user to check their network when the real
    cause is a private repository or a missing release.
    """
    request = urllib.request.Request(
        RELEASES_API,
        headers={"User-Agent": USER_AGENT,
                 "Accept": "application/vnd.github+json"},
    )
    try:
        with urllib.request.urlopen(request, timeout=timeout) as response:
            payload = json.loads(response.read().decode("utf-8"))
    except urllib.error.HTTPError as exc:
        # 404 is what GitHub returns for a private repository when the request
        # carries no token, and for a repository that has no release yet.
        if exc.code == 404:
            log.info("Update check: no public release found (404)")
            return None, "not-found"
        if exc.code in (403, 429):
            log.info("Update check rate limited (%s)", exc.code)
            return None, "rate-limited"
        log.info("Update check failed: %s", exc)
        return None, "error"
    except (urllib.error.URLError, OSError) as exc:
        log.info("Update check failed: %s", exc)
        return None, "offline"
    except (ValueError, json.JSONDecodeError) as exc:
        log.info("Update check returned unusable data: %s", exc)
        return None, "error"
    if not isinstance(payload, dict):
        return None, "error"
    return {
        "tag": payload.get("tag_name") or "",
        "url": payload.get("html_url") or "",
        "notes": payload.get("body") or "",
        "name": payload.get("name") or "",
        # Kept so the caller can install the update without a second request.
        "assets": [
            {
                "name": asset.get("name") or "",
                "url": asset.get("browser_download_url") or "",
                "size": asset.get("size") or 0,
            }
            for asset in (payload.get("assets") or [])
            if isinstance(asset, dict)
        ],
    }, "ok"


def can_self_update():
    """Replacing the running binary only makes sense for the packaged build.

    Running from source, there is nothing to swap: the "program" is the
    interpreter, so the caller falls back to opening the release page.
    """
    return bool(getattr(sys, "frozen", False))


def download_asset(url, destination, timeout=DOWNLOAD_TIMEOUT_SECONDS,
                   progress=None, chunk_size=256 * 1024):
    """Download ``url`` to ``destination``; the path, or None on failure.

    Writes to a temporary sibling and renames on success, so an interrupted
    download can never leave a truncated exe behind that a later run would
    happily install.
    """
    if not url:
        return None
    # Accept a Path as well as a str: string concatenation below would blow up
    # on anything but a plain path string.
    destination = os.fspath(destination)
    try:
        os.makedirs(os.path.dirname(destination) or ".", exist_ok=True)
    except OSError:
        log.exception("Could not create the download directory")
        return None

    partial = destination + ".part"
    request = urllib.request.Request(url, headers={"User-Agent": USER_AGENT})
    try:
        with urllib.request.urlopen(request, timeout=timeout) as response:
            total = int(response.headers.get("Content-Length") or 0)
            written = 0
            with open(partial, "wb") as handle:
                while True:
                    chunk = response.read(chunk_size)
                    if not chunk:
                        break
                    handle.write(chunk)
                    written += len(chunk)
                    if progress is not None:
                        try:
                            progress(written, total)
                        except Exception:
                            log.debug("Download progress callback failed",
                                      exc_info=True)
    except (urllib.error.URLError, OSError, ValueError) as exc:
        log.info("Download failed: %s", exc)
        _quiet_remove(partial)
        return None

    if total > 0 and written != total:
        # Mạng đứt giữa chừng: file .part thiếu bytes nhưng vẫn ghi xuống đĩa.
        # Trước đây chỉ kiểm tra size > 0 nên file cụt vẫn được đổi tên thành
        # exe rồi swap vào, restart lên là hỏng. README hứa "tải thất bại thì
        # bản đang chạy vẫn nguyên" — chỉ đúng khi so đủ Content-Length.
        log.info("Download truncated: got %d of %d bytes", written, total)
        _quiet_remove(partial)
        return None
    if os.path.getsize(partial) <= 0:
        log.info("Download produced an empty file")
        _quiet_remove(partial)
        return None
    try:
        os.replace(partial, destination)
    except OSError:
        log.exception("Could not move the download into place")
        _quiet_remove(partial)
        return None
    return destination


def _quiet_remove(path):
    try:
        os.remove(path)
    except OSError:
        pass


# Windows refuses to overwrite a running executable, so the swap has to happen
# after this process exits. The helper retries the move instead of polling for
# the pid: the move failing is the exact condition it needs to wait for, and it
# keeps retrying only until the process lets go of the file.
_UPDATE_SCRIPT = r"""@echo off
setlocal DisableDelayedExpansion
set /a tries=0
:retry
set /a tries+=1
move /y "%SST_NEW_EXE%" "%SST_CURRENT_EXE%" >nul 2>&1
if not errorlevel 1 goto swapped
if %tries% GEQ 120 goto failed
ping -n 2 127.0.0.1 >nul
goto retry
:failed
start "" "%SST_CURRENT_EXE%"
del "%~f0" >nul 2>&1
exit /b 1
:swapped
start "" "%SST_CURRENT_EXE%"
del "%~f0" >nul 2>&1
exit /b 0
"""


def apply_update(new_path, current_exe, relaunch=True):
    """Replace the running build with ``new_path`` and start it, via a helper.

    ``new_path`` is the downloaded payload: an .exe swaps just the file (the
    old onefile behaviour), a .zip swaps the whole app folder (onedir). Returns
    the path of the helper script that was launched, or None. The caller is
    expected to exit immediately afterwards: the helper waits for this process
    to release its files, then swaps them in.
    """
    new_path = os.path.abspath(new_path)
    current_exe = os.path.abspath(current_exe)
    if not os.path.isfile(new_path):
        log.info("Update payload is missing: %s", new_path)
        return None
    if new_path.lower().endswith(UPDATE_ZIP_SUFFIX):
        return _apply_dir_update(new_path, current_exe, relaunch)
    return _apply_exe_update(new_path, current_exe, relaunch)


def _apply_exe_update(new_exe, current_exe, relaunch=True):
    """Swap the onefile EXE and launch it as an independent PyInstaller process."""
    script = _UPDATE_SCRIPT
    if not relaunch:
        script = script.replace('start "" "%SST_CURRENT_EXE%"', "rem no relaunch")
    helper = None
    try:
        with tempfile.NamedTemporaryFile(mode="w", encoding="ascii",
                                         prefix="sst-update-", suffix=".bat", delete=False) as handle:
            helper = Path(handle.name)
            handle.write(script)
        # cmd and both of its restart branches inherit this environment. The
        # old bootloader may remove its _MEI directory as soon as we exit.
        env = {**os.environ, "PYINSTALLER_RESET_ENVIRONMENT": "1",
               "SST_CURRENT_EXE": current_exe, "SST_NEW_EXE": new_exe}
        subprocess.Popen(
            ["cmd", "/d", "/c", helper.name], cwd=str(helper.parent), env=env,
            creationflags=subprocess.CREATE_NO_WINDOW | subprocess.CREATE_NEW_PROCESS_GROUP,
            stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
            close_fds=True,
        )
    except OSError:
        log.exception("Could not launch the onefile update helper")
        if helper is not None:
            _quiet_remove(helper)
        return None
    log.info("Update helper launched to replace %s", current_exe)
    return str(helper)


# The helper only moves the two PyInstaller components. Other files next to
# the executable can belong to the user, including sibling .old directories.
_DIR_HELPER = r"""param(
    [string]$Target, [string]$CurrentExe, [int]$OwnerPid, [int]$Relaunch
)
$ErrorActionPreference = 'Stop'
$work = $PSScriptRoot
$staged = Join-Path $work 'staged/ScreenShotTool'
$backup = Join-Path $work 'previous'
$exeName = 'ScreenShotTool.exe'
if ([IO.Path]::GetDirectoryName($CurrentExe) -eq $Target) {
    $exeName = [IO.Path]::GetFileName($CurrentExe)
}
$exe = Join-Path $Target $exeName
$runtime = Join-Path $Target '_internal'
$moves = [Collections.Stack]::new()
$discard = $false
$locked = $false
$started = $null
$mutex = [Threading.Mutex]::new($false, 'Local\ScreenShotTool-Update')
function Move-Component($source, $destination) {
    if ([IO.Directory]::Exists($source)) {
        [IO.Directory]::Move($source, $destination)
    } else {
        [IO.File]::Move($source, $destination)
    }
}
function Install-Move($source, $destination) {
    Move-Component $source $destination
    $moves.Push(@($source, $destination))
}
try {
    try { $locked = $mutex.WaitOne(0) }
    catch [Threading.AbandonedMutexException] { $locked = $true }
    if (!$locked) { $discard = $true; exit 1 }
    if ($OwnerPid -gt 0) {
        $owner = Get-Process -Id $OwnerPid -ErrorAction SilentlyContinue
        if ($owner -and !$owner.WaitForExit(120000)) { $discard = $true; exit 1 }
    }
    [IO.Directory]::CreateDirectory($backup) | Out-Null
    if ((Test-Path -LiteralPath $runtime) -and !(Test-Path -LiteralPath $exe -PathType Leaf)) {
        throw 'Destination already contains an unrelated _internal directory.'
    }
    if ((Test-Path -LiteralPath $exe) -and $CurrentExe -ne $exe -and
        !(Test-Path -LiteralPath $runtime -PathType Container)) {
        throw 'Destination already contains another executable.'
    }
    if (Test-Path -LiteralPath $exe) { Install-Move $exe (Join-Path $backup $exeName) }
    if (Test-Path -LiteralPath $runtime) { Install-Move $runtime (Join-Path $backup '_internal') }
    Install-Move (Join-Path $staged '_internal') $runtime
    Install-Move (Join-Path $staged 'ScreenShotTool.exe') $exe
    if ($Relaunch) {
        $env:SCREENSHOTTOOL_UPDATE_ID = Split-Path -Leaf $work
        $env:PYINSTALLER_RESET_ENVIRONMENT = '1'
        $started = Start-Process -FilePath $exe -WorkingDirectory $Target -PassThru
        $ready = Join-Path $work 'ready'
        $deadline = [DateTime]::UtcNow.AddMinutes(2)
        while (!(Test-Path -LiteralPath $ready)) {
            if ($started.HasExited) { throw 'The new build exited before startup completed.' }
            # Keep the backup if startup is unusually slow.
            if ([DateTime]::UtcNow -ge $deadline) { exit 1 }
            Start-Sleep -Milliseconds 200
        }
    }
    $discard = $true
    exit 0
} catch {
    try {
        while ($moves.Count) {
            $pair = $moves.Peek()
            Move-Component $pair[1] $pair[0]
            $null = $moves.Pop()
        }
        $discard = $true
        if ($Relaunch -and (Test-Path -LiteralPath $CurrentExe -PathType Leaf)) {
            Remove-Item Env:SCREENSHOTTOOL_UPDATE_ID -ErrorAction SilentlyContinue
            $env:PYINSTALLER_RESET_ENVIRONMENT = '1'
            Start-Process -FilePath $CurrentExe -WorkingDirectory ([IO.Path]::GetDirectoryName($CurrentExe))
        }
    } catch {
        # Leave the transaction, including any unmoved backup, for recovery.
        $discard = $false
    }
    exit 1
} finally {
    if ($locked) { $mutex.ReleaseMutex() }
    $mutex.Dispose()
    if ($discard) { Remove-Item -LiteralPath $work -Recurse -Force }
}
"""


def _onedir_target_dir(current_exe):
    """Where the onedir build should live.

    A onefile exe usually sits in Downloads or on the Desktop — swapping that
    whole folder would be wrong — so the first onedir install goes to a
    dedicated folder under %LOCALAPPDATA%. An onedir build just replaces its
    own folder in place.
    """
    if is_onefile_build():
        local_appdata = os.environ.get("LOCALAPPDATA") or os.path.join(
            os.path.expanduser("~"), "AppData", "Local")
        return os.path.join(local_appdata, "ScreenShotTool")
    return os.path.dirname(os.path.abspath(current_exe))


def _apply_dir_update(zip_path, current_exe, relaunch=True):
    """Stage both components on the installation volume before exiting."""
    target = Path(_onedir_target_dir(current_exe))
    work = None
    try:
        target.mkdir(parents=True, exist_ok=True)
        work = Path(tempfile.mkdtemp(prefix=".sst-update-", dir=target))
        with zipfile.ZipFile(zip_path) as archive:
            archive.extractall(work / "staged")
        staged = work / "staged" / "ScreenShotTool"
        if not (staged / UPDATE_ASSET_NAME).is_file() or not (staged / "_internal").is_dir():
            raise ValueError("Incomplete onedir update")
        helper = work / "install.ps1"
        helper.write_text(_DIR_HELPER, encoding="utf-8-sig")
        subprocess.Popen(
            ["powershell.exe", "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass",
             "-File", str(helper), str(target), str(current_exe), str(os.getpid()), str(int(relaunch))],
            cwd=tempfile.gettempdir(), creationflags=subprocess.CREATE_NO_WINDOW,
            stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
        )
    except (OSError, ValueError, zipfile.BadZipFile):
        log.exception("Could not prepare the onedir update")
        if work is not None:
            shutil.rmtree(work, ignore_errors=True)
        return None
    return str(helper)


def confirm_update_start():
    """Let the waiting helper retire its backup once the tray and Tk are ready."""
    name = os.environ.pop("SCREENSHOTTOOL_UPDATE_ID", "")
    if not getattr(sys, "frozen", False) or not re.fullmatch(r"\.sst-update-[a-z0-9_]+", name):
        return
    ready = Path(sys.executable).parent / name / "ready"
    try:
        ready.touch(exist_ok=False)
    except OSError:
        log.warning("Could not acknowledge the update", exc_info=True)


def check_async(current_version, callback):
    """Run the check on a worker thread and hand the result to ``callback``.

    ``callback`` receives (release_or_None, current_version) and is expected to
    marshal itself back onto the UI thread. Callbacks that also accept a
    ``reason`` argument get the failure cause ("not-found", "offline",
    "rate-limited", "error") as a third positional argument, so the UI can say
    something truer than "check your network".
    """
    def run():
        release, reason = fetch_latest_release_detailed()
        try:
            try:
                callback(release, current_version, reason)
            except TypeError:
                # Older single-purpose callbacks take two arguments.
                callback(release, current_version)
        except Exception:
            log.exception("Update check callback failed")

    worker = threading.Thread(target=run, daemon=True)
    worker.start()
    return worker
