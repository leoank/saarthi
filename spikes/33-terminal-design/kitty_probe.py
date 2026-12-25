"""The same questions to kitty's own parser, inside `kitty +runpy`: no window is opened."""

import sys

from kitty.fast_data_types import Screen

sys.argv = ["probe.py", "none"]
src = open(PROBE).read().rsplit("\nmain()", 1)[0]  # noqa: F821 (given by run.sh)
g = {}
exec(src, g)


def after(data):
    s = Screen(None, 24, 100, 0, 10, 20)
    view = memoryview(data)
    while view:
        b = s.test_create_write_buffer()
        view = view[s.test_commit_write_buffer(view, b) :]
        s.test_parse_written_data(None)
    return s.cursor.x


print("# kitty's parser")
for key, (word, w) in g["WORDS"].items():
    big = f"\x1b]66;s=2:w={w}:n=3:d=4;{word}\x07".encode()
    print(f"{key:9} printed {after(word.encode())}  by OSC 66 {after(big)} of {2 * w}")
wide = [(c, after(c.encode())) for c in g["SIGNS"]]
print("signs not one cell: " + (", ".join(f"{c} {n}" for c, n in wide if n != 1) or "none"))
