"""Exercise the banner on the real tray menu in a disposable installation."""
from pathlib import Path
import json
import sys
import time

import win32con as wc
import win32gui as gui
import win32process

from verify_seasons import find
from verify_rust_update import tray_window
from windows_smoke import isolated_job, launch, prepare, temporary_root, wait_for


def check(binary, image):
    with temporary_root("sst-tray-editor-") as root:
        path, env, _ = prepare(root, binary)
        config = root / "appdata" / "ScreenShotTool" / "ScreenShotTool_config.json"
        config.write_text(json.dumps(dict(capture_hotkey="Ctrl+Alt+Shift+F11", theme="dark", season="noel")))
        history = root / "appdata" / "ScreenShotTool" / "history"
        history.mkdir()
        (history / "20260318-120000-000.png").write_bytes(image.read_bytes())
        with isolated_job() as job, launch(job, path, env) as (_, pid):
            wait_for(lambda: tray_window(pid), "tray")
            owner = tray_window(pid)
            editor = "ScreenShotToolRustEditor"

            def windows(cls):
                result = []

                def visit(hwnd, _):
                    if (win32process.GetWindowThreadProcessId(hwnd)[1] == pid
                            and gui.IsWindowVisible(hwnd) and gui.GetClassName(hwnd) == cls):
                        result.append(hwnd)

                gui.EnumWindows(visit, None)
                return result

            def banner():
                # The native popup can become visible before MN_GETHMENU
                # returns its handle. A submenu may also be visible.
                def root_menu():
                    for popup in windows("#32768"):
                        handle = gui.SendMessage(popup, 0x1E1, 0, 0)
                        if handle and gui.GetMenuItemID(handle, 0) == 208:
                            return handle
                    return None

                gui.PostMessage(owner, wc.WM_APP + 1, 0, wc.WM_CONTEXTMENU)
                wait_for(root_menu, "tray menu with editor banner", 4)
                menu = root_menu()
                for _ in range(gui.GetMenuItemCount(menu) + 1):
                    if gui.GetMenuState(menu, 0, wc.MF_BYPOSITION) & wc.MF_HILITE:
                        break
                    gui.PostMessage(owner, wc.WM_KEYDOWN, wc.VK_DOWN, 1)
                    time.sleep(.06)
                else:
                    raise AssertionError("Could not focus the banner")
                gui.PostMessage(owner, wc.WM_KEYDOWN, wc.VK_RETURN, 1)
                wait_for(lambda: not windows("#32768"), "dismiss menu", 4)

            banner()
            wait_for(lambda: windows(editor), "blank editor", 5)
            main, = windows(editor)
            assert gui.GetWindowText(main) == "ScreenShotTool"
            assert not windows("ScreenShotTool.Rust.Settings")

            def center():
                _, _, w, h = gui.GetClientRect(main)
                dc = gui.GetDC(main)
                try:
                    return gui.GetPixel(dc, w // 2, h // 2)
                except gui.error:  # Initial maximize has not exposed the client area yet.
                    return None
                finally:
                    gui.ReleaseDC(main, dc)

            def choose(season, mode):
                gui.PostMessage(main, wc.WM_COMMAND, 1004, 0)
                settings = "ScreenShotTool.Rust.Settings"
                wait_for(lambda: find(pid, settings), "appearance window", 4)
                hwnd = find(pid, settings)
                for command in (100 + season, 110 + mode):
                    gui.SendMessage(hwnd, wc.WM_COMMAND, command, 0)
                gui.PostMessage(hwnd, wc.WM_COMMAND, 1, 0)
                wait_for(lambda: not gui.IsWindow(hwnd), "apply theme", 4)
                wait_for(lambda: gui.IsWindowEnabled(main), "editor enabled", 4)

            # COLORREF uses BGR. Check actual GDI output, not config values.
            wait_for(lambda: center() == 0x393312, "dark Christmas sheet", 4)
            choose(5, 1)
            wait_for(lambda: center() == 0xffffff, "light sheet", 4)
            choose(4, 2)
            wait_for(lambda: center() == 0x4c2620, "dark Mid-Autumn sheet", 4)
            gui.SendMessage(main, wc.WM_COMMAND, 1042, 0)
            choose(5, 1)
            time.sleep(.18)
            assert center() == 0x4c2620, "changing theme recolored a modified document"
            print("PASS: blank canvas follows theme and edited pixels stay fixed")
            gui.ShowWindow(main, wc.SW_MINIMIZE)
            wait_for(lambda: gui.IsIconic(main), "minimized", 3)
            # Let the shell complete the focus change before opening another popup.
            time.sleep(.4)
            banner()
            wait_for(lambda: not gui.IsIconic(main), "restore editor", 4)
            assert windows(editor) == [main]
            print("PASS: banner opens a blank editor and restores the same minimized window")

            gui.PostMessage(main, wc.WM_COMMAND, 1000, 0)
            wait_for(lambda: find(pid, "#32770"), "open", 5)
            dialog = find(pid, "#32770")
            time.sleep(.5)
            fields = []
            gui.EnumChildWindows(dialog, lambda c, _: fields.append(c) or True, None)
            field = next(c for c in fields if gui.GetClassName(c) == "Edit"
                         and gui.GetDlgCtrlID(c) in (1001, 1148))
            gui.SendMessage(field, wc.WM_SETTEXT, 0, str(image))
            gui.PostMessage(gui.GetDlgItem(dialog, wc.IDOK), wc.BM_CLICK, 0, 0)
            wait_for(lambda: len(windows(editor)) == 2, "second editor", 5)
            other = next(h for h in windows(editor) if h != main)
            gui.ShowWindow(other, wc.SW_MINIMIZE)
            wait_for(lambda: windows(editor)[0] == main, "first editor active", 4)
            time.sleep(.4)
            banner()
            time.sleep(.2)
            assert windows(editor) == [main, other] and gui.IsIconic(other)
            assert gui.GetWindowText(main) == "ScreenShotTool"
            print("PASS: last active editor wins and neither document is replaced")


if __name__ == "__main__":
    check(*(Path(arg).resolve(strict=True) for arg in sys.argv[1:]))
