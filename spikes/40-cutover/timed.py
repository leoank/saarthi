#!/usr/bin/env python3
"""timed.py <program> <arguments…>: runs it at nice 19 and idle IO; how long it took, on how much processor, with how much memory at most."""
import os, resource, subprocess, sys, time

t = time.time()
code = subprocess.call(["nice", "-n", "19", "ionice", "-c", "3", *sys.argv[1:]])
r = resource.getrusage(resource.RUSAGE_CHILDREN)
print(f"{os.path.basename(sys.argv[1])} {sys.argv[2] if len(sys.argv) > 2 else ''}: exit {code}, {time.time() - t:.1f} s, processor {r.ru_utime:.0f} + {r.ru_stime:.0f} s, "
      f"memory {r.ru_maxrss / (1 << 20 if sys.platform == 'linux' else 1 << 30):.2f} GB")
sys.exit(code)
