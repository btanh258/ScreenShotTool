"""Test the real tray prompts with temporary settings and capture history."""
from pathlib import Path
import json
import sys
import time

import win32con as wc
import win32gui as gui
import win32process

from verify_rust_update import PNG, tray_window
from verify_seasons import find
from windows_smoke import isolated_job, launch, prepare, temporary_root, wait_for


def check(binary):
    with temporary_root("sst-prompts-") as root:
        path, env, _ = prepare(root, binary)
        data = root / "appdata" / "ScreenShotTool"
        history = data / "history"
        history.mkdir()
        photo = history / "20260318-120000-000.png"
        other = history / "unrelated.png"
        photo.write_bytes(PNG)
        other.write_bytes(PNG)
        config = data / "ScreenShotTool_config.json"
        with isolated_job() as job, launch(job, path, env) as (_, pid):
            wait_for(lambda: tray_window(pid), "tray")
            owner = tray_window(pid)
            def menu_handles():
                handles = []
                def visit(hwnd, _):
                    if (win32process.GetWindowThreadProcessId(hwnd)[1] == pid
                            and gui.GetClassName(hwnd) == "#32768" and gui.IsWindowVisible(hwnd)):
                        handles.append(gui.SendMessage(hwnd, 0x1E1, 0, 0))
                gui.EnumWindows(visit, None)
                return handles

            def highlight(menu, index):
                for _ in range(gui.GetMenuItemCount(menu)+1):
                    if gui.GetMenuState(menu, index, wc.MF_BYPOSITION) & wc.MF_HILITE:
                        return
                    gui.PostMessage(owner, wc.WM_KEYDOWN, wc.VK_DOWN, 1)
                    time.sleep(.06)
                raise AssertionError("Item not focused")

            for action in ("enter", "escape", "close", "cancel", "delete"):
                dark = action in ("escape", "cancel")
                prefs = dict(capture_hotkey="Ctrl+Alt+Shift+F11", theme="dark" if dark else "light",
                             season="trung-thu" if dark else "tet")
                config.write_text(json.dumps(prefs), encoding="utf8")
                gui.PostMessage(owner, wc.WM_APP+1, 0, wc.WM_CONTEXTMENU)
                wait_for(menu_handles, "tray menu", 4)
                menu = menu_handles()[0]
                recent = next(i for i in range(gui.GetMenuItemCount(menu))
                              if gui.GetSubMenu(menu, i) and gui.GetMenuItemID(gui.GetSubMenu(menu, i), 0) == 300)
                highlight(menu, recent)
                gui.PostMessage(owner, wc.WM_KEYDOWN, wc.VK_RIGHT, 1)
                wait_for(lambda: len(menu_handles()) == 2, "recent menu", 4)
                submenu = gui.GetSubMenu(menu, recent)
                index = gui.GetMenuItemCount(submenu)-1
                assert gui.GetMenuItemID(submenu, index) == 203
                highlight(submenu, index)
                gui.PostMessage(owner, wc.WM_KEYDOWN, wc.VK_RETURN, 1)
                prompt = lambda: find(pid, "ScreenShotTool.Rust.Prompt")
                wait_for(prompt, "confirmation prompt", 4)
                hwnd = prompt()
                assert gui.GetWindowText(hwnd) == "Xóa lịch sử ảnh?"
                assert photo.exists()
                if action in ("enter", "escape"):
                    key = wc.VK_RETURN if action == "enter" else wc.VK_ESCAPE
                    gui.PostMessage(gui.GetDlgItem(hwnd, 2), wc.WM_KEYDOWN, key, 1)
                else:
                    cmd = {"close":401, "cancel":2, "delete":1}[action]
                    gui.PostMessage(gui.GetDlgItem(hwnd, cmd), wc.BM_CLICK, 0, 0)
                wait_for(lambda: not gui.IsWindow(hwnd), "dismiss prompt", 5)
                if action == "delete":
                    wait_for(lambda: not photo.exists(), "delete capture", 4)
                else:
                    assert photo.read_bytes() == PNG
                assert other.read_bytes() == PNG
                print("PASS: history prompt", action)


if __name__ == "__main__":
    check(Path(sys.argv[1]).resolve(strict=True))
