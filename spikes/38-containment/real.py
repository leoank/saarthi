#!/usr/bin/env python3
"""Real claude in a sandbox as the node makes it now: crates/node/tests/boxes_real.rs under the deployed `saarthi run`, for its
account. Two haiku turns. Build first: cargo test -p saarthi-node --test boxes_real --no-run, and give the binary."""
import json, os, sys

sys.path.insert(0, f"{os.path.dirname(os.path.abspath(__file__))}/../33-confinement")
from sandbox import ROOT, account

os.makedirs(f"{ROOT}/work")
out, err = account("real", [os.path.abspath(sys.argv[1]), "--ignored", "--nocapture"], timeout=300)
print("\n".join(open(f"{ROOT}/io-real/{f}").read() for f in ("out", "err")))
