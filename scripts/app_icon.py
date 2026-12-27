"""Regenerate the primary Windows icon from rust/assets/app.svg with Edge."""
from pathlib import Path
from struct import pack
from playwright.sync_api import sync_playwright

root = Path(__file__).resolve().parents[1]
svg = (root / 'rust/assets/app.svg').read_text('utf-8-sig')
sizes = (16, 20, 24, 32, 40, 48, 64, 96, 128, 256)
entries, images = [], []
offset = 6 + len(sizes) * 16
with sync_playwright() as pw:
    browser = pw.chromium.launch(channel='msedge')
    page = browser.new_page()
    for size in sizes:
        page.set_viewport_size(dict(width=size, height=size))
        art = svg
        if size <= 24:
            art = art.replace('stroke-width="20"', 'stroke-width="25"').replace('r="33"', 'r="37"')
        page.set_content('<style>body{margin:0}svg{display:block;width:100%;height:auto}</style>'+art)
        data = page.screenshot(omit_background=True)
        entries.append(pack('<BBBBHHII', size % 256, size % 256, 0, 0, 1, 32, len(data), offset))
        images.append(data)
        offset += len(data)
    browser.close()
(root / 'icon_ScreenShotTool.ico').write_bytes(pack('<HHH', 0, 1, len(entries)) + b''.join(entries + images))
