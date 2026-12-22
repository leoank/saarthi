#!/usr/bin/env bash
# EXP-20261222-rr5m5s: what saarthi-node costs an app outside the workspace.
# The app is crates/node/examples/app.rs as a package of its own in a temporary directory,
# depending on saarthi-node by git from a one-commit copy of this working tree, with its own
# lock, target directory and cargo git cache. Each argument is one variant:
#   default         the crate's default features
#   none            default-features = false
#   a,b             those features and no default ones
# Only a variant that names (or defaults to) shells or tailnet is given LIBGHOSTTY_VT or
# LIBTAILSCALE_LIB_DIR; `default-bare` is the default features given neither.
# Prints per variant: whether cargo fetched yajna, crates compiled, the cold release build's
# seconds, the binary's bytes as built and stripped, and the dependencies it links beside the
# system's. E2E=1 then runs each app against target/debug/saarthi-hub on loopback, with a
# script standing in for claude, and prints the reply it collected.
# Run from the repo root in the dev shell: nix develop -c <this script> default none ...
set -euo pipefail
root=$PWD
tmp=$(cd "$(mktemp -d)" && pwd -P)
trap 'kill $(jobs -p) 2>/dev/null || true; rm -rf "$tmp"' EXIT
ghostty=${LIBGHOSTTY_VT:?run in the dev shell} tailscale=${LIBTAILSCALE_LIB_DIR:?run in the dev shell}
unset LIBGHOSTTY_VT LIBTAILSCALE_LIB_DIR CARGO_TARGET_DIR

mkdir "$tmp/saarthi" "$tmp/registry"
git ls-files -co --exclude-standard -z -- Cargo.toml Cargo.lock crates | rsync -a --from0 --files-from=- ./ "$tmp/saarthi/"
git -C "$tmp/saarthi" init -q
git -C "$tmp/saarthi" add .
git -C "$tmp/saarthi" -c user.name=a -c user.email=a@x -c commit.gpgsign=false commit -q -m copy

e2e() { # $1 the app's binary
  local d=$tmp/e2e; rm -rf "$d"; mkdir -p "$d/work"
  cat > "$d/claude" <<'FAKE'
#!/bin/sh
id=""; url=""
while [ $# -gt 0 ]; do
  case "$1" in
    --session-id|--resume) id="$2"; shift ;;
    --settings) url=$(printf '%s' "$2" | grep -o 'http://[^"]*/hook' | head -1); shift ;;
  esac
  shift
done
[ -n "$url" ] || url=$(grep -o 'http://[^"]*/hook' "$CLAUDE_CONFIG_DIR/settings.json" | head -1)
post() { curl -s -X POST -H 'Content-Type: application/json' --data-binary "$1" "$url" > /dev/null; }
while IFS= read -r line; do
  case "$line" in *'"type":"user"'*)
    post "{\"hook_event_name\":\"UserPromptSubmit\",\"session_id\":\"$id\",\"cwd\":\"$PWD\",\"prompt\":\"go\"}"
    post "{\"hook_event_name\":\"Stop\",\"session_id\":\"$id\",\"cwd\":\"$PWD\",\"last_assistant_message\":\"done in $(basename "$PWD")\"}"
    echo '{"type":"result","subtype":"success"}' ;;
  esac
done
FAKE
  chmod +x "$d/claude"
  echo "app-node t-app app=test-client" > "$d/nodes"; echo "test-client t-client" > "$d/clients"
  echo "work tok-work" > "$d/accounts"; echo t-client > "$d/ct"; echo t-app > "$d/nt"
  "$root/target/debug/saarthi-hub" --listen 127.0.0.1:7791 --db "$d/hub.db" --node-tokens "$d/nodes" \
    --client-tokens "$d/clients" --claude-tokens "$d/accounts" > "$d/hub.log" 2>&1 &
  local hub=$!
  for _ in $(seq 50); do nc -z 127.0.0.1 7791 2>/dev/null && break; sleep 0.1; done
  # The example takes claude from its PATH through a login shell; its own copy here names it.
  SAARTHI_HUB=http://127.0.0.1:7791 APP_CLIENT_TOKEN_FILE=$d/ct APP_NODE_TOKEN_FILE=$d/nt APP_STATE=$d/node \
    APP_ROOT=$d/work APP_CLAUDE_TOKEN=work APP_JOB=1234 APP_CLAUDE=$d/claude timeout 60 "$1" "go" || echo "FAILED: $(tail -3 "$d/hub.log")"
  kill $hub; wait $hub 2>/dev/null || true
}

results=()
for v in "$@"; do
  app=$tmp/$v; mkdir -p "$app/src" "$app/cargo"
  ln -s "$tmp/registry" "$app/cargo/registry"
  case $v in
    default|default-bare) features='' ;;
    none) features=', default-features = false' ;;
    *) features=", default-features = false, features = [\"${v//,/\", \"}\"]" ;;
  esac
  cat > "$app/Cargo.toml" <<TOML
[package]
name = "app"
version = "0.0.0"
edition = "2024"
[dependencies]
anyhow = "1"
saarthi-client = { git = "file://$tmp/saarthi" }
saarthi-node = { git = "file://$tmp/saarthi"$features }
tokio = { version = "1", features = ["macros", "rt-multi-thread", "time"] }
[workspace]
TOML
  sed 's|claude: String::new(),|claude: std::env::var("APP_CLAUDE").unwrap_or_default(),|' \
    "$tmp/saarthi/crates/node/examples/app.rs" > "$app/src/main.rs"
  # The same versions as the workspace's, so variants differ by features alone.
  cp "$tmp/saarthi/Cargo.lock" "$app/Cargo.lock"
  env=(CARGO_HOME="$app/cargo")
  case $v in default|*shells*|daemon) env+=(LIBGHOSTTY_VT="$ghostty") ;; esac
  case $v in default|*tailnet*|daemon) env+=(LIBTAILSCALE_LIB_DIR="$tailscale") ;; esac
  (cd "$app" && env "${env[@]}" cargo fetch -q 2>&1 | tail -3)
  yajna=$(ls "$app/cargo/git/db" 2>/dev/null | grep -q '^yajna' && echo true || echo false)
  t0=$(date +%s)
  if ! (cd "$app" && env "${env[@]}" cargo build --release --offline) > "$app/log" 2>&1; then
    echo "== $v: does not build: $(grep -m1 -A1 -E "panicked|^error" "$app/log" | tr '\n' ' ')"
    results+=("$v" false "$yajna" 0 0 0 0); continue
  fi
  s=$(( $(date +%s) - t0 )); bin=$app/target/release/app
  crates=$(grep -cE "^ *Compiling" "$app/log")
  size=$(wc -c < "$bin"); cp "$bin" "$app/stripped"; strip "$app/stripped"; stripped=$(wc -c < "$app/stripped")
  echo "== $v: $crates crates in $s s, $size bytes, $stripped stripped; yajna fetched: $yajna"
  results+=("$v" true "$yajna" "$crates" "$s" "$size" "$stripped")
  if [ -n "${E2E:-}" ]; then echo "   its job's reply: $(e2e "$bin")"; fi
  rm -rf "$app/target"
done
python3 -c '
import json, sys
a = sys.argv[1:]
print("===RESULT===", json.dumps({a[i]: {"builds": a[i+1] == "true", "fetches_yajna": a[i+2] == "true", "crates": int(a[i+3]),
  "seconds": int(a[i+4]), "bytes": int(a[i+5]), "stripped": int(a[i+6])} for i in range(0, len(a), 7)}))' "${results[@]}"
