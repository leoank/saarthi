#!/usr/bin/env bash
# For the owner, as root on the hub's machine: sudo bash take-copy.sh <user>. A copy of the live hub's database for
# EXP-20261224-j0eeyq (and EXP-B1) in ~<user>/exp-b4, mode 0700, without the tables that hold credentials.
# The live file is opened read-only, by the hub's own user, at idle priority. One step under one read
# lock: `.backup` starts over at each write of the hub's. Not VACUUM INTO: it renumbers the rowids the search index keeps.
set -euo pipefail
who=$1; to=$(getent passwd "$who" | cut -d: -f6)/exp-b4; live=${LIVE:-/srv/saarthi/hub.db}
work=$(mktemp -d /var/tmp/exp-b4.XXXXXX); chown saarthi-hub "$work"
trap 'rm -rf "$work"' EXIT
py=$(nix build --no-link --print-out-paths nixpkgs#python3)/bin/python3
runuser -u saarthi-hub -- nice -n 19 ionice -c 3 "$py" -I - "$live" "$work/hub.db" <<'P'
import sqlite3, sys
src, to = sqlite3.connect(f"file:{sys.argv[1]}?mode=ro", uri=True), sqlite3.connect(sys.argv[2])
src.backup(to)
to.execute("PRAGMA secure_delete = ON")  # the dropped pages are zeroed, not only freed
for t in ("claude_secrets", "claude_tokens", "tokens", "enrolments", "admin_sessions", "passkeys", "push_endpoints"):
    to.execute(f"DROP TABLE IF EXISTS {t}")
to.commit()
to.execute("PRAGMA journal_mode = DELETE")
print("tables left:", to.execute("SELECT count(*) FROM sqlite_master WHERE type = 'table'").fetchone()[0])
P
install -d -m 0700 -o "$who" "$to"
install -m 0600 -o "$who" "$work/hub.db" "$to/hub.db"
ls -l "$to"
