#!/usr/bin/env python3
"""The fixed code's own output, resumed: run 3's compacted session onto ghost001, and that fork
back onto rogue, built by `fixed` (crates/node's functions). SRC=<run 3's source.pkl>."""
import importlib, tempfile
from fork import *

r3 = importlib.import_module("run-3")
subprocess.run(["cargo", "build", "-q"], cwd=f"{HERE}/fixed", check=True)
FIXED = os.environ.get("CARGO_TARGET_DIR", f"{HERE}/fixed/target") + "/debug/fixed"


def case(name, text, frm, cwd, root, sid0, to, tdir, troot):
    sid, tcwd, tmem = new_id(), f"{to.home}/src/{tdir}", f"{to.home}/src/{troot}"
    out = tempfile.mkdtemp(dir=r3.rogue.root)
    mem = f"{out}/from-memory"
    os.mkdir(mem)
    src = f"{frm.cfg}/projects/{enc(root)}/memory"
    for f in frm.sh(f"ls {src}").stdout.split():
        open(f"{mem}/{f}", "w").write(frm.get(f"{src}/{f}"))
    said = subprocess.run([FIXED, out, mem, cwd, frm.home, sid0, tcwd, to.home, tmem, sid], input="\n".join(hub_lines(text)), capture_output=True, text=True, check=True).stdout
    path, made = to.transcript(tcwd, sid), open(f"{out}/fork.jsonl").read()
    to.put(path, made)
    for f in os.listdir(f"{out}/memory"):
        to.put(f"{to.cfg}/projects/{enc(tmem)}/memory/{f}", open(f"{out}/memory/{f}").read())
    r = to.turn(tcwd, "--resume", sid, r3.Q)
    after = to.get(path)
    L = [json.loads(l) for l in after.splitlines()]
    sent = {m for d in L if d["type"] == "api-request-shape" for x in d["shape"]["system"] for m in re.findall(r"[^\s`\"]*/projects/([^\s`\"/]*)/memory", x["text"])}
    row = {"case": name, "to": f"{to.name}:{tdir}", "built": said.strip(), "is_error": r.get("is_error"),
           "answer": (r.get("result") or str(r))[:900].replace(to.root, "$R").replace(enc(to.root), "$R"),
           "prompt_names_the_target_s_memory": sent == {enc(tmem)},
           "old_place_left_in_the_fork": sorted(n for n, s in (("cwd", cwd), ("encoded cwd", enc(cwd)), ("encoded memory root", enc(root)), ("home", frm.home)) if s in made)}
    print(json.dumps(row), flush=True)
    return after, to, tcwd, tmem, sid


frm, cwd, root, sid0, _, compacted, _ = r3.src
there = case("compacted, onto ghost001", compacted, frm, cwd, root, sid0, r3.ghost, "one-wt", "one")
case("and back onto rogue", *there, r3.rogue, "three-wt", "three")
