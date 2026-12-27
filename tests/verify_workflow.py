"""Verify actual dialogs and unsaved edits without changing user settings or clipboard."""
from pathlib import Path
import ctypes
import struct
import sys
import time

import win32clipboard
import win32con as wc
import win32gui as gui

from verify_seasons import find
from verify_rust_update import tray_window
from windows_smoke import isolated_job, launch, prepare, temporary_root, wait_for


def check(binary, image):
    with temporary_root("sst-workflow-") as root:
        path, env, _ = prepare(root, binary)
        with isolated_job() as job, launch(job, path, env, str(image)) as (process, pid):
            def window(cls):
                wait_for(lambda: find(pid, cls), cls, 6)
                return find(pid, cls)

            def close(hwnd, button):
                if button is None:
                    gui.PostMessage(hwnd, wc.WM_CLOSE, 0, 0)
                else:
                    gui.PostMessage(gui.GetDlgItem(hwnd, button), wc.BM_CLICK, 0, 0)
                wait_for(lambda: not gui.IsWindow(hwnd), "dialog closed", 5)

            def text(control):
                buf = bytearray(512)
                length = gui.SendMessage(control, wc.WM_GETTEXT, 256, buf)
                return bytes(buf[:length*2]).decode("utf-16-le")

            def choose_file(filename):
                dlg = window("#32770")
                time.sleep(.5)
                fields = []
                gui.EnumChildWindows(dlg, lambda c, _: fields.append(c) or True, None)
                field = next(c for c in fields if gui.GetClassName(c) == "Edit"
                             and gui.GetDlgCtrlID(c) in (1001, 1148))
                gui.SendMessage(field, wc.WM_SETTEXT, 0, str(filename))
                assert text(field) == str(filename)
                close(dlg, wc.IDOK)

            def resources():
                time.sleep(0.12)
                get = ctypes.windll.user32.GetGuiResources
                return tuple(get(ctypes.c_void_p(int(process)), kind) for kind in (0, 1))

            main = window("ScreenShotToolRustEditor")
            # Hold the clipboard briefly to exercise failure, without replacing user data.
            copy = gui.GetDlgItem(main, 1002)
            assert text(copy) == "Sao chép"
            original_bounds = gui.GetWindowRect(copy)
            for _ in range(2):
                win32clipboard.OpenClipboard()
                try:
                    gui.SendMessage(copy, wc.BM_CLICK, 0, 0)
                finally:
                    win32clipboard.CloseClipboard()
                assert text(copy) == "Thử lại", text(copy)
                assert gui.GetWindowRect(copy) == original_bounds
                time.sleep(1.1)
            assert text(copy) == "Thử lại"
            wait_for(lambda: text(copy) == "Sao chép", "copy caption restored", 2)
            print("PASS: busy clipboard, repeat, stable button bounds and timer reset")
            settings = "ScreenShotTool.Rust.Settings"
            gui.PostMessage(main, wc.WM_COMMAND, 1006, 0)
            about = window(settings)
            gui.PostMessage(about, wc.WM_COMMAND, 4, 0)
            wait_for(lambda: find(pid, settings) not in (None, about), "shortcut dialog", 5)
            shortcuts = window(settings)
            undo = gui.GetDlgItem(shortcuts, 21)
            save = gui.GetDlgItem(shortcuts, 1)
            gui.SendMessage(undo, wc.WM_SETTEXT, 0, "Ctrl+S")
            assert not gui.IsWindowEnabled(save)
            gui.SendMessage(undo, wc.WM_SETTEXT, 0, "Ctrl+V")
            assert not gui.IsWindowEnabled(save)
            gui.SendMessage(undo, wc.WM_SETTEXT, 0, "Ctrl+U")
            assert gui.IsWindowEnabled(save)
            close(shortcuts, 1)
            labels = []
            gui.EnumChildWindows(about, lambda c, _: labels.append(text(c)) or True, None)
            assert "Ctrl+U / Ctrl+Y" in labels and "Ctrl+V" in labels, labels
            close(about, 401)
            print("PASS: fixed shortcut conflicts and live About labels")
            for cycle in range(11):
                for command in (1004, 1006, 1017):
                    gui.PostMessage(main, wc.WM_COMMAND, command, 0)
                    close(window(settings), 401)
                    wait_for(lambda: gui.IsWindowEnabled(main), "editor enabled", 5)
                if cycle == 0:
                    before = resources()
            after = resources()
            print("GDI/USER objects over 30 dialogs", before, after)
            assert all(0 < count <= start+3 for start, count in zip(before, after))
            gui.SendMessage(main, wc.WM_COMMAND, 1042, 0)
            gui.PostMessage(main, wc.WM_COMMAND, 1001, 0)
            close(window("#32770"), wc.IDCANCEL)
            wait_for(lambda: gui.IsWindowEnabled(main), "cancel Save As", 5)
            time.sleep(0.15)
            gui.SendMessage(main, wc.WM_COMMAND, 1019, 0)
            gui.SendMessage(main, wc.WM_COMMAND, 1020, 0)
            gui.PostMessage(main, wc.WM_COMMAND, 1000, 0)
            choose_file(image)
            wait_for(lambda: find(pid, "ScreenShotToolRustEditor") not in (main,None), "second editor", 5)
            other = window("ScreenShotToolRustEditor")
            gui.SendMessage(other, wc.WM_COMMAND, 1042, 0)
            close(other, None)
            assert gui.IsWindow(main)
            gui.PostMessage(main, wc.WM_COMMAND, 1001, 0)
            output = root / "Ảnh đã xoay.png"
            choose_file(output)
            wait_for(output.is_file, "saved image", 5)
            def dimensions(path):
                return struct.unpack(">II", path.read_bytes()[16:24])
            assert dimensions(output) == dimensions(image)[::-1]
            print("PASS: open separately, rotate, save to a Unicode path")
            wait_for(lambda: output.name in gui.GetWindowText(main), "updated editor title", 5)
            gui.SendMessage(main, wc.WM_COMMAND, 1042, 0)
            gui.PostMessage(tray_window(pid), wc.WM_CLOSE, 0, 0)
            wait_for(lambda: not gui.IsWindow(main) and not tray_window(pid), "exit without save prompt", 5)
            print("PASS: cancel Save As, undo, redo, close unsaved editor and exit without prompts")


if __name__ == "__main__":
    check(*(Path(arg).resolve(strict=True) for arg in sys.argv[1:]))
