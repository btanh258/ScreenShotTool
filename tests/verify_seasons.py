"""Exercise the release editor and appearance window in an isolated Windows job."""
import json
from pathlib import Path
import sys
import time

import win32con
import win32gui
import win32process

from windows_smoke import isolated_job, launch, prepare, temporary_root, wait_for


def find(pid, name):
    matches = []

    def visit(hwnd, _):
        if win32process.GetWindowThreadProcessId(hwnd)[1] == pid and win32gui.GetClassName(hwnd) == name and win32gui.IsWindowVisible(hwnd):
            matches.append(hwnd)

    win32gui.EnumWindows(visit, None)
    return next(iter(matches), None)


def check(binary, image):
    with temporary_root("sst-appearance-") as root:
        path, env, _ = prepare(root, binary)
        config = root / "appdata" / "ScreenShotTool" / "ScreenShotTool_config.json"
        other = dict(capture_hotkey="Ctrl+Alt+Shift+F11", capture_toast_enabled=False,
                     toast_position="custom", toast_custom_position={"x": 0.31, "y": 0.26, "monitor": "DISPLAY1"},
                     editor_hotkeys={"undo": "Ctrl+U"}, width=8)
        config.write_text(json.dumps(dict(other, theme="light")), encoding="utf8")

        def read():
            return json.loads(config.read_text(encoding="utf-8-sig"))

        for run in range(2):
            with isolated_job() as job, launch(job, path, env, str(image)) as (_, pid):
                editor = lambda: find(pid, "ScreenShotToolRustEditor")
                dialog = lambda: find(pid, "ScreenShotTool.Rust.Settings")
                wait_for(editor, "editor", 10)
                window = editor()
                win32gui.ShowWindow(window, win32con.SW_RESTORE)
                win32gui.MoveWindow(window, 20, 20, 1112, 682, True)

                def choose(index, mode, apply):
                    before = read()
                    win32gui.PostMessage(window, win32con.WM_COMMAND, 1004, 0)
                    wait_for(dialog, "appearance window", 5)
                    page = dialog()
                    for command in (100+index, 110+mode):
                        win32gui.SendMessage(page, win32con.WM_COMMAND, command, 0)
                    assert read() == before, {k:(before.get(k),v) for k,v in read().items() if before.get(k)!=v}
                    win32gui.PostMessage(page, win32con.WM_COMMAND, 1 if apply else 2, 0)
                    wait_for(lambda: not win32gui.IsWindow(page), "commit/cancel", 5)
                    if not apply:
                        assert read() == before, {k:(before.get(k),v) for k,v in read().items() if before.get(k)!=v}
                    for k, v in other.items():
                        assert read()[k] == v, k

                if run == 0:
                    choose(3, 2, False)
                    for i in range(12):
                        choose(i//2, 1+i%2, True)
                        assert read()["season"] == ["tet", "ban", "bien", "thu", "trung-thu", "noel"][i//2]
                        assert read()["theme"] == ["light", "dark"][i%2]
                else:
                    assert read()["season"] == "noel" and read()["theme"] == "dark"
                    choose(6, 0, True)
                    assert read()["season"] == "auto" and read()["theme"] == "system"
                    win32gui.PostMessage(window, win32con.WM_COMMAND, 1006, 0)
                    wait_for(dialog, "about", 5)
                    page = dialog()
                    win32gui.PostMessage(page, win32con.WM_CLOSE, 0, 0)
                    wait_for(lambda: not win32gui.IsWindow(page), "close about", 5)
                win32gui.PostMessage(window, win32con.WM_CLOSE, 0, 0)
                wait_for(lambda: not win32gui.IsWindow(window), "close editor", 5)
    print("PASS: 12 palettes, cancel, restart, automatic modes, existing toast and shortcut settings, About")


if __name__ == "__main__":
    check(Path(sys.argv[1]).resolve(strict=True), Path(sys.argv[2]).resolve(strict=True))
