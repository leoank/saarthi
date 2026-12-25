#!/usr/bin/env python3
"""untouched.py <baseline log> <spike log>, in the spike's clone: that no test that was there was changed, in its
text or by its name; prints counts."""
import re, subprocess, sys

old = lambda p: subprocess.run(["git", "show", "HEAD:" + p], capture_output=True, text=True).stdout
changed = subprocess.run(["git", "diff", "--name-only", "HEAD"], capture_output=True, text=True).stdout.split()
print("files under a tests/ directory changed:", [p for p in changed if "/tests/" in p])
module = lambda s: s[s.index("mod tests {"):] if "mod tests {" in s else ""
alone = lambda s: re.findall(r"#\[cfg\(test\)\]\n#\[test\]\nfn (\w+)\(\) \{\n(.*?)\n\}\n", s, re.S)
same = 0
for p in (p for p in changed if p.endswith(".rs")):
    a, b = old(p), open(p).read()
    if module(a) != module(b) or alone(a) != alone(b):
        print("differs:", p)
    same += len(re.findall(r"#\[(?:tokio::)?test", module(a))) + len(alone(a))
print("tests in the changed files, their text the same:", same)
names = lambda f: {l.split()[1] for l in open(f) if l.startswith("test ") and " ... " in l}
was, now = names(sys.argv[1]), names(sys.argv[2])
print("tests gone:", sorted(was - now), "new:", len(now - was))
