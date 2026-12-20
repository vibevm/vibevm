#!/usr/bin/env python3
"""Render terminal captures (.ansi) to PNG screenshots.

A capture is the final screen of a TUI or CLI run saved as text with SGR
colour sequences (for example `tmux capture-pane -e -p`). The script turns
each capture into a standalone HTML page and photographs it with headless
Chrome, so a wave's captures can be looked at as pictures without anyone
re-reading escape codes.

    ansi-shot.py captures/wave6c -o shots/
    ansi-shot.py a.ansi b.ansi -o shots/ --scale 1 --no-frame
    ansi-shot.py captures/ -o shots/ --html-only

Requires Python 3.8+ and Chrome or Chromium (not needed with --html-only).
Pillow is optional: with it the PNG is cropped to the terminal window.
Only SGR sequences are interpreted; any other escape sequence is dropped.
"""
import argparse
import concurrent.futures
import html
import os
import re
import shutil
import subprocess
import sys
import tempfile
import unicodedata
from pathlib import Path

SGR = re.compile(r"\x1b\[([0-9;:]*)m")
OTHER_ESC = re.compile(r"\x1b\[[0-9;?:]*[A-Za-ln-z]|\x1b[()][0-9A-B]|\x1b[=>]")
DEFAULT_FG, DEFAULT_BG = "#c2beb2", "#22211e"
PAGE_BG = "#0e0e0d"
BASE16 = [
    "#1c1b19", "#d9654f", "#7fb5a8", "#e5b567", "#6c99bb", "#b08fc7", "#6fb3b8", "#c2beb2",
    "#5a574f", "#e89b7e", "#9fd0c4", "#f0cd8f", "#8fb6d4", "#c9aedb", "#93cdd1", "#faf9f5",
]
CHROME_NAMES = [
    "google-chrome", "google-chrome-stable", "chromium", "chromium-browser", "chrome",
]
CHROME_PATHS = [
    "/opt/google/chrome/chrome",
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    "/Applications/Chromium.app/Contents/MacOS/Chromium",
    r"C:\Program Files\Google\Chrome\Application\chrome.exe",
    r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
]


def xterm256(n):
    if n < 16:
        return BASE16[n]
    if n < 232:
        n -= 16
        levels = [0, 95, 135, 175, 215, 255]
        return "#%02x%02x%02x" % (levels[n // 36], levels[n // 6 % 6], levels[n % 6])
    v = 8 + (n - 232) * 10
    return "#%02x%02x%02x" % (v, v, v)


def fresh_state():
    return {"fg": None, "bg": None, "bold": False, "dim": False, "italic": False,
            "underline": False, "reverse": False, "strike": False}


def apply_sgr(state, params):
    codes = [int(x) if x else 0 for x in re.split("[;:]", params)] if params else [0]
    k = 0
    while k < len(codes):
        v = codes[k]
        if v == 0:
            state.update(fresh_state())
        elif v == 1:
            state["bold"] = True
        elif v == 2:
            state["dim"] = True
        elif v == 3:
            state["italic"] = True
        elif v == 4:
            state["underline"] = True
        elif v == 7:
            state["reverse"] = True
        elif v == 9:
            state["strike"] = True
        elif v == 22:
            state["bold"] = state["dim"] = False
        elif v == 23:
            state["italic"] = False
        elif v == 24:
            state["underline"] = False
        elif v == 27:
            state["reverse"] = False
        elif v == 29:
            state["strike"] = False
        elif v in (38, 48):
            key = "fg" if v == 38 else "bg"
            if k + 4 < len(codes) and codes[k + 1] == 2:
                state[key] = "#%02x%02x%02x" % tuple(c & 255 for c in codes[k + 2:k + 5])
                k += 4
            elif k + 2 < len(codes) and codes[k + 1] == 5:
                state[key] = xterm256(codes[k + 2] & 255)
                k += 2
        elif v == 39:
            state["fg"] = None
        elif v == 49:
            state["bg"] = None
        elif 30 <= v <= 37:
            state["fg"] = BASE16[v - 30]
        elif 40 <= v <= 47:
            state["bg"] = BASE16[v - 40]
        elif 90 <= v <= 97:
            state["fg"] = BASE16[v - 90 + 8]
        elif 100 <= v <= 107:
            state["bg"] = BASE16[v - 100 + 8]
        k += 1


def span_style(state):
    fg, bg = state["fg"] or DEFAULT_FG, state["bg"]
    if state["reverse"]:
        fg, bg = (bg or DEFAULT_BG), fg
    style = "color:%s;" % fg
    if bg:
        style += "background:%s;" % bg
    if state["bold"]:
        style += "font-weight:700;"
    if state["dim"]:
        style += "opacity:.6;"
    if state["italic"]:
        style += "font-style:italic;"
    deco = [d for d, on in (("underline", state["underline"]),
                            ("line-through", state["strike"])) if on]
    if deco:
        style += "text-decoration:%s;" % " ".join(deco)
    return style


def cells(text):
    """Keep combining marks with their base and reserve two cells for wide text."""
    cluster = ""
    for ch in text:
        if cluster and not (unicodedata.category(ch) in ("Mn", "Me", "Cf")
                            or cluster.endswith("\u200d")):
            yield cluster, 2 if unicodedata.east_asian_width(cluster[0]) in "WF" else 1
            cluster = ""
        cluster += ch
    if cluster:
        yield cluster, 2 if unicodedata.east_asian_width(cluster[0]) in "WF" else 1


def grid_text(text):
    result = []
    for cluster, width in cells(text):
        mask = ord(cluster[0]) - 0x2800
        if 0 <= mask <= 255:
            # Unicode dots 1..8 run down each column, then across the bottom.
            dots = ''.join('<circle cx="%d" cy="%d" r="1.25"/>' % (x, y)
                           for bit, (x, y) in enumerate(((2, 2), (2, 6), (2, 10),
                                                         (6, 2), (6, 6), (6, 10),
                                                         (2, 14), (6, 14)))
                           if mask & (1 << bit))
            result.append('<svg viewBox="0 0 8 16" fill="currentColor">%s</svg>' % dots)
        else:
            result.append('<span class="c%d">%s</span>' % (width, html.escape(cluster)))
    return ''.join(result)


def ansi_to_html(text):
    """Return the capture as HTML spans, one text line per screen row."""
    text = OTHER_ESC.sub("", text.replace("\r\n", "\n").replace("\r", ""))
    lines = text.split("\n")
    while lines and not SGR.sub("", lines[-1]).strip():
        lines.pop()
    state, rows = fresh_state(), []
    for line in lines:
        row, pos = [], 0
        for m in SGR.finditer(line):
            if m.start() > pos:
                row.append('<span style="%s">%s</span>'
                           % (span_style(state), grid_text(line[pos:m.start()])))
            apply_sgr(state, m.group(1))
            pos = m.end()
        if pos < len(line):
            row.append('<span style="%s">%s</span>'
                       % (span_style(state), grid_text(line[pos:])))
        rows.append("".join(row))
    return "\n".join(rows)


def page(body, title, frame, font_px):
    bar = '<div class="bar"><i></i><i></i><i></i><b>%s</b></div>' % html.escape(title)
    return """<!DOCTYPE html><meta charset="utf-8"><title>%s</title><style>
html,body{margin:0;background:%s}
.w{display:inline-block;padding:28px;background:%s}
.t{border-radius:12px;overflow:hidden;box-shadow:0 0 0 1px #3a3833;background:%s}
.bar{height:34px;background:#2b2a26;display:flex;align-items:center;gap:8px;padding:0 14px}
.bar i{width:12px;height:12px;border-radius:50%%;background:#5a574f;display:block}
.bar b{margin-left:10px;font:500 12px system-ui,sans-serif;color:#8a867c}
pre{margin:0;padding:10px 12px;font:%dpx/1.25 "JetBrains Mono","Cascadia Mono","DejaVu Sans Mono",Menlo,Consolas,monospace;color:%s;background:%s}
pre{font-variant-ligatures:none;--cell:%dpx;direction:ltr}
pre>span{display:inline-block;vertical-align:top;height:1.25em}
.c1,.c2,pre svg{display:inline-block;vertical-align:top;width:var(--cell);height:1.25em;text-align:center;text-decoration:inherit;overflow:hidden}
.c2{width:calc(2 * var(--cell))}
</style><div class="w"><div class="t">%s<pre>%s</pre></div></div>""" % (
        html.escape(title), PAGE_BG, PAGE_BG, DEFAULT_BG, font_px, DEFAULT_FG, DEFAULT_BG,
        max(1, round(font_px * 0.6)), bar if frame else "", body)


def find_chrome(explicit):
    if explicit:
        return explicit
    env = os.environ.get("CHROME")
    if env:
        return env
    for name in CHROME_NAMES:
        found = shutil.which(name)
        if found:
            return found
    for path in CHROME_PATHS:
        if os.path.exists(path):
            return path
    return None


def crop(png):
    try:
        from PIL import Image, ImageChops
    except ImportError:
        return False
    im = Image.open(png).convert("RGB")
    box = ImageChops.difference(im, Image.new("RGB", im.size, im.getpixel((1, 1)))).getbbox()
    if box:
        pad = 40
        im.crop((max(0, box[0] - pad), max(0, box[1] - pad),
                 min(im.width, box[2] + pad), min(im.height, box[3] + pad))).save(png)
    return True


def render(src, out_dir, args, chrome):
    text = src.read_text(encoding="utf-8", errors="replace")
    plain = SGR.sub("", OTHER_ESC.sub("", text)).rstrip("\n").split("\n")
    cols, rows = max((sum(w for _, w in cells(line)) for line in plain), default=80), len(plain)
    doc = page(ansi_to_html(text), src.stem, not args.no_frame, args.font_size)
    if args.html_only:
        dst = out_dir / (src.stem + ".html")
        dst.write_text(doc, encoding="utf-8")
        return dst
    dst = out_dir / (src.stem + ".png")
    # Generous window: the page is cropped afterwards (or left padded without Pillow).
    width = cols * max(1, round(args.font_size * 0.6)) + 140
    height = int(rows * args.font_size * 1.25) + 160
    with tempfile.TemporaryDirectory() as tmp:
        page_file = Path(tmp) / "page.html"
        page_file.write_text(doc, encoding="utf-8")
        cmd = [chrome, "--headless=new", "--no-sandbox", "--disable-gpu", "--hide-scrollbars",
               "--force-device-scale-factor=%g" % args.scale,
               "--window-size=%d,%d" % (width, height),
               "--user-data-dir=%s" % (Path(tmp) / "profile"),
               "--screenshot=%s" % dst, page_file.as_uri()]
        done = subprocess.run(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE,
                              timeout=120)
    if not dst.exists():
        raise RuntimeError("Chrome produced no screenshot for %s: %s"
                           % (src, done.stderr.decode(errors="replace")[-400:]))
    crop(dst)
    return dst


def collect(inputs):
    files = []
    for item in inputs:
        p = Path(item)
        if p.is_dir():
            files.extend(sorted(p.rglob("*.ansi")))
        elif p.is_file():
            files.append(p)
        else:
            sys.exit("ansi-shot: no such file or directory: %s" % item)
    return files


def main():
    ap = argparse.ArgumentParser(description="Render .ansi terminal captures to PNG.")
    ap.add_argument("inputs", nargs="+", help=".ansi files or directories (searched recursively)")
    ap.add_argument("-o", "--out", required=True, help="output directory")
    ap.add_argument("--scale", type=float, default=2, help="device pixel ratio (default 2)")
    ap.add_argument("--font-size", type=int, default=15, help="font size in px (default 15)")
    ap.add_argument("--no-frame", action="store_true", help="omit the window title bar")
    ap.add_argument("--html-only", action="store_true", help="write HTML pages, skip Chrome")
    ap.add_argument("--chrome", help="path to Chrome/Chromium (default: $CHROME or autodetect)")
    ap.add_argument("-j", "--jobs", type=int, default=min(8, os.cpu_count() or 2))
    args = ap.parse_args()

    files = collect(args.inputs)
    if not files:
        sys.exit("ansi-shot: no .ansi files found")
    chrome = None
    if not args.html_only:
        chrome = find_chrome(args.chrome)
        if not chrome:
            sys.exit("ansi-shot: Chrome not found; pass --chrome, set $CHROME, or use --html-only")
    out_dir = Path(args.out)
    out_dir.mkdir(parents=True, exist_ok=True)

    failed = 0
    with concurrent.futures.ThreadPoolExecutor(max_workers=max(1, args.jobs)) as pool:
        futures = {pool.submit(render, f, out_dir, args, chrome): f for f in files}
        for fut in concurrent.futures.as_completed(futures):
            try:
                print(fut.result())
            except Exception as exc:  # report every failure, keep rendering the rest
                failed += 1
                print("ansi-shot: %s: %s" % (futures[fut], exc), file=sys.stderr)
    if failed:
        sys.exit("ansi-shot: %d of %d captures failed" % (failed, len(files)))


if __name__ == "__main__":
    main()
