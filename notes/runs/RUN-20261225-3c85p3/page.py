"""The test page, one variant by name: `python3 page.py <margin: 0|16mm> <inset: clone|table>`."""

import sys

margin, inset = sys.argv[1:3]
text = "".join(f"<p id=p{i}>Paragraph {i}. " + "The page goes under the frame and comes out on the next one. " * 6 + "</p>" for i in range(1, 41))
toc = "<ul>" + "".join(f'<li><a href="#p{i}">Paragraph {i}</a></li>' for i in (1, 20, 40)) + "</ul>"
body = f"<main>{toc}{text}</main>"
if inset == "table":
    body = f"<table><thead><tr><td></td></tr></thead><tbody><tr><td>{toc}{text}</td></tr></tbody><tfoot><tr><td></td></tr></tfoot></table>"
print(f"""<!doctype html><meta charset=utf-8><title>print</title><style>
@page {{ size: A4; margin: {margin}; @bottom-center {{ content: "page " counter(page); color: #fff; font: 12px monospace; }} }}
html {{ background: #203040; color: #fff; print-color-adjust: exact; -webkit-print-color-adjust: exact; }}
body {{ margin: 0; font: 15px/24px sans-serif; }}
.frame {{ position: fixed; inset: 6mm; border: 2px solid #f80; }}
main {{ padding: 16mm; box-decoration-break: clone; -webkit-box-decoration-break: clone; }}
table {{ border-collapse: collapse; }} td {{ padding: 0 16mm; }} thead td, tfoot td {{ height: 16mm; }}
a::after {{ content: ", page " target-counter(attr(href), page); }}
a {{ color: inherit; }}
</style><div class=frame></div>{body}""")
