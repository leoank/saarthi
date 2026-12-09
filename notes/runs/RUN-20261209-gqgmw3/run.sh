#!/bin/sh
# RUN-20261209-gqgmw3 for EXP-20261209-gmkec8: the app's conversation rows built in Kotlin
# (as Session.kt does on every change) against the core's port over uniffi, as a function of
# the whole list (a) and as a view keeping the items (b), timed on the Android emulator.
#
# Usage, from the repo root: notes/runs/RUN-20261209-gqgmw3/run.sh [transcript.jsonl [lines]]
#   lines             at most this many of its user, assistant and system lines (default all)
#   transcript.jsonl  optional: a long Claude Code transcript for the "real" fixture. It is
#                     private: converted into a scratch file and pushed to the emulator only,
#                     never committed. Without it only the synthetic fixture runs (seeded,
#                     the same everywhere).
# Needs: the dev shells (`nix develop`, `nix develop .#android`), and the emulator AVD
# `rc2s2` under ~/.local/state/rc2s2/android/avd (started here on port 5590 if not running).
set -eu
cd "$(git rev-parse --show-toplevel)"
run=notes/runs/RUN-20261209-gqgmw3
scratch=${TMPDIR:-/tmp}/fold-bench.$$
mkdir -p "$scratch"
trap 'rm -rf "$scratch"' EXIT

# 1. The port agrees with the Kotlin's rules on a hand-made session (unit tests).
nix develop -c cargo test -q -p saarthi-core --lib fold

# 2. The real fixture: each transcript line an event, as the node sends it.
if [ -n "${1:-}" ]; then
  python3 -I - "$1" "${2:-0}" > "$scratch/fold-real.json" <<'EOF'
import json, sys
events = []
limit = int(sys.argv[2])
with open(sys.argv[1]) as f:
    for i, line in enumerate(f):
        line = line.rstrip("\n")
        try:
            kind = json.loads(line).get("type", "")
        except ValueError:
            continue
        # Only these become items (conversation.rs, `items`); the rest only make the file big.
        if kind not in ("user", "assistant", "system"):
            continue
        if limit and len(events) >= limit:
            break
        events.append({"seq": i + 1, "time_ms": 1_800_000_000_000 + i * 1000,
                       "source": "EVENT_SOURCE_TRANSCRIPT", "kind": kind, "payload": line})
json.dump({"session": {"id": "real"}, "events": events}, sys.stdout)
EOF
fi

# 3. The core for arm64 Android with its bindings (Gradle's buildCore), and the test APK.
nix develop .#android -c sh -c 'cd android && gradle --no-watch-fs -q :agents:assembleDebugAndroidTest'
apk=android/agents/build/outputs/apk/androidTest/debug/agents-debug-androidTest.apk

# 4. The emulator.
dev=emulator-5590
if ! nix develop .#android -c adb devices | grep -q "^$dev[[:space:]]*device"; then
  nix develop .#android -c sh -c "ANDROID_AVD_HOME=\$HOME/.local/state/rc2s2/android/avd nohup emulator -avd rc2s2 -port 5590 -no-snapshot -no-boot-anim -no-window -no-audio >/dev/null 2>&1 &"
  nix develop .#android -c sh -c "adb -s $dev wait-for-device; until [ \"\$(adb -s $dev shell getprop sys.boot_completed | tr -d '\r')\" = 1 ]; do sleep 2; done"
fi

# 5. Install, run, collect.
nix develop .#android -c sh -c "
  adb -s $dev install -r -t $apk >/dev/null
  adb -s $dev shell rm -f /data/local/tmp/fold-real.json
  if [ -f $scratch/fold-real.json ]; then adb -s $dev push $scratch/fold-real.json /data/local/tmp/ >/dev/null; fi
  adb -s $dev shell am instrument -w me.leoank.saarthi.agents.test/me.leoank.saarthi.FoldBench
  adb -s $dev shell rm -f /data/local/tmp/fold-real.json
" > "$scratch/instrument.txt"
nix develop .#android -c adb -s $dev shell getprop ro.build.fingerprint > "$run/device.txt"
if grep -q "error=" "$scratch/instrument.txt"; then cat "$scratch/instrument.txt" >&2; exit 1; fi
# Lines between "results=" and the INSTRUMENTATION_CODE line are one JSON object each.
sed -n '/results=/,/INSTRUMENTATION_CODE/p' "$scratch/instrument.txt" | sed 's/^.*results=//' | grep '^{' | tee "$run/results.jsonl" |
  while read -r line; do echo "===RESULT=== $line"; done
