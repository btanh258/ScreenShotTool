# -*- mode: python ; coding: utf-8 -*-
from pathlib import PurePath
from PyInstaller.utils.hooks import collect_submodules

app = Analysis(
    ["ScreenShotTool.pyw"],
    datas=[("icon_ScreenShotTool.ico", ".")],
    hiddenimports=[
        *collect_submodules("pystray"), *collect_submodules("PIL"),
        "win32clipboard", "win32gui", "win32con", "win32api",
        "pystray._win32", "keyboard", "cv2", "numpy",
        "ui_editor_io", "ui_updates", "ui_extras",
    ],
    excludes=["matplotlib", "pytest"],
)

# The cv2 hook collects video codecs alongside the image-processing extension.
# Filter by destination basename in both tables before creating either binary.
def keep_entry(entry):
    name = PurePath(entry[0]).name.lower()
    return not (name.startswith("opencv_videoio_ffmpeg") and name.endswith(".dll"))

app.binaries = list(filter(keep_entry, app.binaries))
app.datas = list(filter(keep_entry, app.datas))
pyz = PYZ(app.pure)
options = dict(name="ScreenShotTool", icon="icon_ScreenShotTool.ico", console=False)
folder_exe = EXE(pyz, app.scripts, [], exclude_binaries=True, **options)
COLLECT(folder_exe, app.binaries, app.datas, name="ScreenShotTool")
EXE(pyz, app.scripts, app.binaries, app.datas, [], **options)
