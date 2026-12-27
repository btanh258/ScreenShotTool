"""Check custom window controls, color picking and wheel persistence in isolation."""
import json
from pathlib import Path
import sys

import win32con as wc
import win32gui as gui

from verify_seasons import find
from windows_smoke import isolated_job, launch, prepare, temporary_root, wait_for


def check(binary, image):
    with temporary_root("sst-controls-") as root:
        path, env, _ = prepare(root, binary)
        config = root / "appdata" / "ScreenShotTool" / "ScreenShotTool_config.json"
        config.write_text(json.dumps(dict(width=7, capture_hotkey="Ctrl+Alt+Shift+F11")), encoding="utf8")

        def saved_width():
            return json.loads(config.read_text("utf-8-sig"))["width"]

        with isolated_job() as job, launch(job, path, env, str(image)) as (_, pid):
            editor = "ScreenShotToolRustEditor"
            wait_for(lambda: find(pid, editor), "editor")
            main = find(pid, editor)

            def open_page(command, cls="ScreenShotTool.Rust.Settings"):
                gui.PostMessage(main, wc.WM_COMMAND, command, 0)
                wait_for(lambda: find(pid, cls), cls)
                hwnd = find(pid, cls)
                x, y = gui.ClientToScreen(hwnd, (32, 23))
                assert gui.SendMessage(hwnd, wc.WM_NCHITTEST, 0, (x & 65535) | (y << 16)) == wc.HTCAPTION
                return hwnd

            def close_page(hwnd):
                gui.PostMessage(gui.GetDlgItem(hwnd, 401), wc.BM_CLICK, 0, 0)
                wait_for(lambda: not gui.IsWindow(hwnd), "close dialog")

            keys = open_page(1017)
            gui.SendMessage(gui.GetDlgItem(keys, 3), wc.BM_CLICK, 0, 0)
            assert gui.IsWindowEnabled(gui.GetDlgItem(keys, 1))
            close_page(keys)
            assert json.loads(config.read_text("utf-8-sig"))["capture_hotkey"] == "Ctrl+Alt+Shift+F11"
            for command in (1004, 1006):
                page = open_page(command)
                style = gui.GetWindowLong(page, wc.GWL_EXSTYLE)
                assert style & wc.WS_EX_APPWINDOW and style & wc.WS_EX_TOPMOST
                ids = []
                gui.EnumChildWindows(page, lambda child, _: ids.append(gui.GetDlgCtrlID(child)) or True, None)
                assert 402 not in ids
                close_page(page)
            color = open_page(1033, "ScreenShotTool.ColorDialog")
            w, h = gui.GetClientRect(color)[2:]
            coord = round(w * 140 / 566) | (round(h * 282 / 588) << 16)
            field = gui.GetDlgItem(color, 113)
            before = gui.SendMessage(field, wc.WM_GETTEXTLENGTH, 0, 0)
            gui.SendMessage(color, wc.WM_LBUTTONDOWN, 1, coord)
            gui.SendMessage(color, wc.WM_LBUTTONUP, 0, coord)
            assert gui.SendMessage(field, wc.WM_GETTEXTLENGTH, 0, 0) > before
            close_page(color)
            swatch = gui.GetDlgItem(main, 1033)
            if gui.IsWindowVisible(swatch):
                sx, sy = gui.ClientToScreen(swatch, (8, 8))
                before = config.read_bytes()
                for _ in range(3):
                    gui.SendMessage(swatch, wc.WM_MOUSEWHEEL, 30 << 16, (sx & 65535) | (sy << 16))
                    assert config.read_bytes() == before
                gui.SendMessage(swatch, wc.WM_MOUSEWHEEL, 30 << 16, (sx & 65535) | (sy << 16))
                assert config.read_bytes() != before
            x, y = gui.ClientToScreen(main, (w // 2, h // 2))
            # A partial scroll over the tool rail or a zoom gesture must not change the brush.
            rx, ry = gui.ClientToScreen(main, (48, 230))
            for point, flags, delta in [((rx, ry), 0, 90), ((x, y), 0, 30),
                                        ((x, y), wc.MK_CONTROL, 90), ((x, y), 0, 30)]:
                px, py = point
                gui.SendMessage(main, wc.WM_MOUSEWHEEL, (delta << 16) | flags,
                                (px & 65535) | (py << 16))
            field = gui.GetDlgItem(main, 2000)
            def width_text():
                data = bytearray(32)
                length = gui.SendMessage(field, wc.WM_GETTEXT, 16, data)
                return bytes(data[:length*2]).decode("utf-16-le")
            assert width_text() == "7", width_text()
            for _ in range(11):
                gui.SendMessage(main, wc.WM_MOUSEWHEEL, 30 << 16, (x & 65535) | (y << 16))
            wait_for(lambda: saved_width() == 10, "fractional wheel events")
            gui.SendMessage(main, wc.WM_MOUSEWHEEL, 120 << 16, (x & 65535) | (y << 16))
            gui.SendMessage(main, wc.WM_CLOSE, 0, 0)
            wait_for(lambda: not gui.IsWindow(main), "editor exit")
            assert saved_width() == 11
    print("PASS: caption, cancel, hue slider, high-resolution wheel, save on close")


if __name__ == "__main__":
    check(Path(sys.argv[1]).resolve(strict=True), Path(sys.argv[2]).resolve(strict=True))
