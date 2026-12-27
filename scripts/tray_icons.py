"""Compile transparent seasonal Windows tray resources from vector paths. Dev only."""
from pathlib import Path
from struct import pack
from playwright.sync_api import sync_playwright

root = Path(__file__).resolve().parents[1] / 'rust/assets/tray'
root.mkdir(exist_ok=True)
palettes = [
    ('ef4934','a10e29','ffe57f','ff9977'),
    ('d94a96','832074','fff0fd','ffadde'),
    ('119dc0','005889','ffefac','75e8ff'),
    ('d9791b','913100','ffe193','ffc469'),
    ('6959cf','3f298d','ffdc80','c8baff'),
    ('00877b','07504b','dffffe','68e2cb'),
]

def glyph(i):
    if i in (0,1):
        petal = ('<circle cx="16" cy="9.6" r="4.8"/>' if i == 0 else
                 '<path d="M16 16Q7 8 13 5L16 7 19 5Q25 8 16 16Z"/>')
        return ''.join(f'<g transform="rotate({72*j} 16 16)">{petal}</g>' for j in range(5)) + '<circle cx="16" cy="16" r="3.1" fill="var(--detail)"/>'
    if i == 2:
        return '<path d="M15 4V19H5ZM18 8L27 19H18Z"/><path d="M4 21H28L24 26H8Z" fill="var(--detail)"/>'
    if i == 3:
        return '<path d="M16 3L20 10 24 8 23 14 28 13 26 18 28 20 18 23 17 28 15 28 15 23 4 20 6 18 4 13 9 14 8 8 12 10Z"/>'
    if i == 4:
        return '<path d="M11 4H21V7H11ZM11 23H21V26H17V29H15V26H11Z"/><rect x="5" y="9" width="22" height="12" rx="5"/><path stroke="var(--detail)" stroke-width="2.3" fill="none" d="M13 9Q10 15 13 21M19 9Q22 15 19 21"/>'
    return ''.join(f'<path transform="rotate({j*60} 16 16)" d="M16 16V5M12 8L16 11L20 8" stroke="currentColor" stroke-width="2.7" stroke-linecap="round" fill="none"/>' for j in range(6))

def vector(scene):
    i=scene//2
    a,b,fg,light=palettes[i]
    detail='ffffff' if i==2 else b
    if scene%2:
        a,b,fg,detail=light,fg,b,('ffffff' if i!=4 else light)
    return f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32" style="width:100%;height:100%;--detail:#{detail};color:#{fg}">
    <defs><linearGradient id="g" x2=".3" y2="1"><stop stop-color="#{a}"/><stop offset="1" stop-color="#{b}"/></linearGradient></defs>
    <rect x=".6" y=".6" width="30.8" height="30.8" rx="6.5" fill="url(#g)" stroke="#{fg}" stroke-opacity=".6" stroke-width="1.2"/>
    <path d="M11 5H7Q5 5 5 7V11 M21 5H25Q27 5 27 7V11 M5 21V25Q5 27 7 27H11 M27 21V25Q27 27 25 27H21" fill="none" stroke="{'#20162c' if scene%2 else '#ffffff'}" stroke-width="3.4" stroke-linejoin="round" stroke-linecap="round"/>
    <g transform="translate(16 16) scale(.64) translate(-16 -16)" fill="currentColor">{glyph(i)}</g></svg>'''

with sync_playwright() as pw:
    browser = pw.chromium.launch(channel='msedge')
    page=browser.new_page(viewport={'width':64,'height':64})
    for scene in range(12):
        page.set_content('<style>body{margin:0}</style>'+vector(scene))
        sizes=(16,20,24,32,40,48,64)
        entries,images=[],[]
        offset=6+len(sizes)*16
        for size in sizes:
            page.set_viewport_size(dict(width=size,height=size))
            data=page.screenshot(omit_background=True)
            entries.append(pack('<BBBBHHII',size,size,0,0,1,32,len(data),offset))
            images.append(data)
            offset+=len(data)
        (root/f'{scene}.ico').write_bytes(pack('<HHH',0,1,len(entries))+b''.join(entries+images))
    browser.close()
