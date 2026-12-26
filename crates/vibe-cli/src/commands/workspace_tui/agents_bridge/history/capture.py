"""Rasterize the 120x36 frame exported by the History test (Pillow)."""
import re
import subprocess
import sys
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont

root, name = Path(sys.argv[1]), sys.argv[2]
live = root / 'live'
font_path = subprocess.check_output(['fc-match', '-f', '%{file}', 'JetBrains Mono'], text=True)
font = ImageFont.truetype(font_path, 30)
fallback = ImageFont.truetype("DejaVuSans.ttf", 26)
image = Image.new('RGB', (2292, 1542), '#0e0e0d')
draw = ImageDraw.Draw(image)
draw.rounded_rectangle((40, 40, 2251, 1501), 24, '#22211e', '#45433e', 2)
for x in [82, 122, 162]:
    draw.ellipse((x-12, 64, x+12, 88), '#595750')
draw.text((210, 57), name, '#918e88', ImageFont.truetype(font_path, 24))
for y, line in enumerate((live / (name+'.ansi')).read_text().splitlines()):
    x = 0
    for token in re.findall(r'\x1b\[[0-9;]*m|[^\x1b]', line):
        if token.startswith('\x1b'):
            vals = list(map(int, token[2:-1].split(';')))
            if vals == [0]:
                fg, bg, bold = '#e0dfd8', '#141413', False
            elif vals == [7]:
                fg, bg = bg, fg
            elif vals == [1]:
                bold = True
            elif vals[:2] == [38, 2]:
                fg = tuple(vals[2:])
            elif vals[:2] == [48, 2]:
                bg = tuple(vals[2:])
            continue
        left, top = 66 + x*18, 130 + round(y*37.5)
        draw.rectangle((left, top, left+17, 129+round((y+1)*37.5)), bg)
        if token != ' ':
            glyph_font = fallback if token in "⎇ⁿ" else font
            if token == '⌕':
                glyph_font = ImageFont.truetype('DejaVuSansMono.ttf', 29)
            draw.text((left, top-1), token, fg, glyph_font, stroke_width=int(bold))
        x += 1
image.save(live / (name+'.png'))
if name == '21-history-ru-T3-120x36':
    pair = Image.new('RGB', (4584, 1542))
    pair.paste(Image.open(root / 'target' / (name+'.png')))
    pair.paste(image, (2292, 0))
    pair.save(root / 'side-by-side' / '21-history-target-vs-live.png')
