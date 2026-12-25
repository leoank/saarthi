"""The page on the act over the tabs, after the sixth build: three answers and what was there, from pictures the app itself
took (`python3 design/tools/area.py <pictures> <out.html>`; they are called area-<0 to 3>-<f|u>-<tab>.png)."""

import base64
import io
import sys
from pathlib import Path

from PIL import Image

TABS = ("agents", "yajna", "machines", "more")
ANSWERS = (
    ("1", "A. The keystone", "Our pick, built", "A tile in the middle of the border says what the act is, and its words stand under it in the middle. Nothing that one writes on begins in the middle. The tile is the handle too: open, it has the arrow that closes."),
    ("2", "B. The plate", "", "The only full ground in the app. Nobody can miss it, and it is louder than what needs you."),
    ("3", "C. The seal", "", "A square like a machine's badge, where the right thumb is, and at the left where it would be done. The words are pushed into a corner, and a left hand has far to go."),
    ("0", "As it was", "", "An arrow and a word at the left, in a line: a field to write in."),
)


def picture(path, wide):
    im = Image.open(path).convert("RGB")
    im = im.resize((wide, im.height * wide // im.width), Image.LANCZOS).quantize(128, dither=Image.Dither.NONE)
    out = io.BytesIO()
    im.save(out, "PNG", optimize=True)
    return f'<img alt="{path.stem}" src="data:image/png;base64,{base64.b64encode(out.getvalue()).decode()}">'


def main():
    shots, out = Path(sys.argv[1]), Path(sys.argv[2])
    parts = []
    for k, name, mark, why in ANSWERS:
        folded = "".join(f"<figure>{picture(shots / f'area-{k}-f-{t}.png', 516)}<figcaption>{t}</figcaption></figure>" for t in TABS)
        wide = "".join(f"<figure>{picture(shots / f'area-{k}-u-{t}.png', 690)}<figcaption>{t}, unfolded</figcaption></figure>" for t in TABS)
        opened = f"<figure>{picture(shots / 'area-1-open.png', 516)}<figcaption>open: the words have gone to the margin</figcaption></figure>" if k == "1" else ""
        parts.append(f'<section><h2>{name} <em>{mark}</em></h2><p>{why}</p><div class="f">{folded}{opened}</div><details><summary>unfolded</summary><div class="u">{wide}</div></details></section>')
    out.write_text(f"""<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width"><title>The act over the tabs</title><style>
body{{margin:0;background:#121010;color:#e9e2d2;font:15px/24px "IBM Plex Mono",ui-monospace,Menlo,monospace}}main{{max-width:1720px;margin:auto;padding:24px}}
h1{{font-size:20px}}h2{{font-size:17px;margin:56px 0 0;border-top:1px solid #3a3532;padding-top:16px}}em{{color:#7fb8a4;font-style:normal;font-weight:400}}p,li,figcaption,summary{{color:#a69d8c;max-width:90ch}}
.f{{display:grid;grid-template-columns:repeat(auto-fill,minmax(250px,1fr));gap:16px}}.u{{display:grid;grid-template-columns:repeat(auto-fill,minmax(400px,1fr));gap:16px}}
figure{{margin:0}}img{{display:block;width:100%}}summary{{cursor:pointer;padding:12px 0}}</style>
<main><h1>The act over the tabs, so that it reads as an act</h1>
<p>You said that it reads like a text field. All three stay in the ornate border, which you liked, and open the same sheet. The app drew every picture itself.</p>
<ol><li>Which of the three? We would take A. Our doubt: its words are quieter than B's plate.</li></ol>
{"".join(parts)}</main></html>""")
    print(out, out.stat().st_size // 1000, "kB")


main()
