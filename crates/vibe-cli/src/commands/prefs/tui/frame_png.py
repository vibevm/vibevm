"""Render the true-color SGR emitted by the settings capture fixture."""
from pathlib import Path
import re
import sys
import unicodedata
from PIL import Image, ImageDraw, ImageFont

source = Path(sys.argv[1])
fonts = [ImageFont.truetype(f'DejaVuSansMono{suffix}.ttf', 16) for suffix in ('', '-Bold')]
image = Image.new('RGB', (1200, 36 * 22))
draw = ImageDraw.Draw(image)
for row, line in enumerate(source.read_text(encoding='utf8').splitlines()):
    x = 0
    for codes, text in re.findall(r'\x1b\[([0-9;]+)m([^\x1b]*)', line):
        colors = {38: (220, 220, 220), 48: (24, 24, 30)}
        params = iter(map(int, codes.split(';')))
        bold = False
        for code in params:
            if code == 1:
                bold = True
            elif code in colors:
                assert next(params) == 2
                colors[code] = (next(params), next(params), next(params))
        for char in text:
            width = 20 if unicodedata.east_asian_width(char) in 'WF' else 10
            y = row * 22
            draw.rectangle((x, y, x + width - 1, y + 21), fill=colors[48])
            draw.text((x, y + 1), char, font=fonts[bold], fill=colors[38])
            x += width
    assert x == 1200, (row, x)
image.save(source.with_suffix('.png'))
