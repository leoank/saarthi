#!/usr/bin/env bash
# The thinned half of run-1.sh alone, after what it showed was mended. As run-1.sh: run-2.sh <directory of hub.db>.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd); hub=$here/../../target/release/saarthi-hub; b=$here/target/release/migrated; cd "$1"
rm -f thin*.db*; cp hub.db thin.db
nice -n 19 "$b" thin thin.db 14; nice -n 19 "$hub" migrate-v1 thin.db thin2.db; nice -n 19 "$b" compare thin.db thin2.db
rm -f thin.db* thin2.db*
sha256sum hub.db | cut -c1-16
