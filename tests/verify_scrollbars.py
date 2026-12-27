"""Regression for native hover animations painting over seasonal scrollbars.

Use --live in an unlocked session, leaving the mouse idle, to exercise
Windows hover animations. PrintWindow would trigger a fresh owner-paint
and mask the bug, so sample the live control DC instead.
"""
import ctypes
import json
from pathlib import Path
import sys
import time

import win32con as wc
import win32gui as gui

from verify_seasons import find
from windows_smoke import isolated_job, launch, prepare, temporary_root, wait_for


def check(binary, image, live):
    user = ctypes.windll.user32
    initial = last = gui.GetCursorPos()

    def move(point):
        nonlocal last
        if not live:
            return
        if gui.GetCursorPos() != last:
            raise RuntimeError("Mouse in use, stopping scrollbar test")
        assert user.SetCursorPos(*point)
        last = point

    try:
        with temporary_root("sst-scroll-") as root:
            path, env, _ = prepare(root, binary)
            config = root / "appdata" / "ScreenShotTool" / "ScreenShotTool_config.json"
            for mode, season in (("dark", "noel"), ("light", "tet")):
                config.write_text(json.dumps(dict(theme=mode, season=season, capture_hotkey="Ctrl+Alt+Shift+F11")))
                with isolated_job() as job, launch(job, path, env, str(image)) as (_, pid):
                    cls = "ScreenShotToolRustEditor"
                    wait_for(lambda: find(pid, cls), "editor", 8)
                    main = find(pid, cls)
                    gui.ShowWindow(main, wc.SW_RESTORE)
                    gui.MoveWindow(main, 10, 10, 1180, 575, True)
                    for _ in range(6):
                        gui.SendMessage(main, wc.WM_COMMAND, 1037, 0)
                    away = gui.ClientToScreen(main, (345, 305))
                    move(away)
                    time.sleep(.35)
                    # Moving and resizing EDIT can leave its top padding in
                    # the default Windows colour even after the text repaints.
                    field = gui.GetDlgItem(main, 2000)
                    _, _, fw, fh = gui.GetClientRect(field)
                    dc = gui.GetDC(field)
                    try:
                        padding = gui.GetPixel(dc, fw // 5, 1)
                        paper = gui.GetPixel(dc, fw // 5, fh // 2)
                        assert padding == paper != -1, (mode, "width", hex(padding), hex(paper))
                    finally:
                        gui.ReleaseDC(field, dc)
                    for control in (2002, 2003, 2001):
                        bar = gui.GetDlgItem(main, control)
                        assert gui.IsWindowVisible(bar), control
                        _, _, w, h = gui.GetClientRect(bar)
                        vertical = control != 2002
                        length, cross = (h, w) if vertical else (w, h)

                        def scroll():
                            info = (ctypes.c_int * 7)(28, 7)
                            assert user.GetScrollInfo(bar, 2, info)
                            return info[3] + 1, info[4], info[5]

                        def geometry():
                            total, page, pos = scroll()
                            thumb = max(2 * cross, round(length * page / total))
                            start = round((length - thumb) * pos / (total - page))
                            return start, start + thumb

                        def point(at, across=cross // 2):
                            return (across, at) if vertical else (at, across)

                        def sample():
                            start, end = geometry()
                            mid = (start + end) // 2
                            dc = gui.GetDC(bar)
                            try:
                                return (gui.GetPixel(dc, *point(mid, 1)),
                                        gui.GetPixel(dc, *point(mid)))
                            finally:
                                gui.ReleaseDC(bar, dc)

                        def hover(at):
                            if not live:
                                x, y = point(at)
                                gui.PostMessage(bar, wc.WM_MOUSEMOVE, 0, x | (y << 16))
                                return
                            pt = gui.ClientToScreen(bar, point(at))
                            assert gui.WindowFromPoint(pt) == bar, "Test scrollbar obscured"
                            move(pt)

                        def post(msg, at):
                            x, y = point(at)
                            gui.PostMessage(bar, msg, 0 if msg == wc.WM_LBUTTONUP else 1, x | (y << 16))
                            time.sleep(.07)

                        start, end = geometry()
                        assert 0 <= start < end <= length
                        mid = (start + end) // 2
                        paper, grip = sample()
                        assert paper != grip and paper != 0xf0f0f0, (mode, control, paper, grip)
                        for pos in (mid, 4, length - 5, mid):
                            hover(pos)
                            for _ in range(6):
                                time.sleep(.055)
                                bg, fg = sample()
                                assert bg == paper, (mode, control, hex(paper), hex(bg))
                            if live:
                                assert fg != grip and fg != paper, (mode, control, hex(fg))
                        post(wc.WM_LBUTTONDOWN, mid)
                        hover(mid + 18)
                        time.sleep(.12)
                        post(wc.WM_LBUTTONUP, mid + 18)
                        wait_for(lambda: geometry()[0] > start, f"{mode} {control} drag", 2)
                        move(away)
                        gui.PostMessage(bar, 0x02A3, 0, 0)  # WM_MOUSELEAVE
                        time.sleep(.35)
                        assert sample() == (paper, grip), (mode, control, sample())
                        # The former arrow regions now belong to the same
                        # track. A click pages once, without native auto-repeat.
                        for at in (1, length - 2):
                            hover(at)
                            time.sleep(.08)
                            total, page, before = scroll()
                            expected = max(0, before - page) if at == 1 else min(total - page, before + page)
                            post(wc.WM_LBUTTONDOWN, at)
                            samples = []
                            for _ in range(8):
                                samples.append(sample()[0])
                                time.sleep(.055)
                            post(wc.WM_LBUTTONUP, at)
                            assert all(bg == paper for bg in samples), (mode, control, samples)
                            assert scroll()[2] == expected, (mode, control, at, expected, scroll())
                        move(away)
                        print("PASS:", mode, control, "hover, drag, leave, page at both ends", flush=True)
    finally:
        if live and gui.GetCursorPos() == last:
            user.SetCursorPos(*initial)


if __name__ == "__main__":
    check(Path(sys.argv[1]).resolve(strict=True), Path(sys.argv[2]).resolve(strict=True),
          "--live" in sys.argv[3:])
