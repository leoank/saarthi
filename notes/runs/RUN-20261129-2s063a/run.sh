#!/usr/bin/env bash
# Re-creates RUN-20261129-2s063a for EXP-20261127-1gz93p: the parts that run on one machine
# without the owner's tailnet or devices. Run from the repo root inside the dev shell:
#   nix develop -c notes/runs/RUN-20261129-2s063a/run.sh
# It builds spikes/18-passkeys, makes a throwaway CA and a certificate for localhost, and
# serves the spike's page twice: on http://localhost:7781 (localhost is a secure context)
# and on https://localhost:7782 with the certificate from files (H3's mechanics). It checks
# the TLS listener against the CA with curl, then keeps both up for drive.js, which a
# Playwright Chromium with a virtual authenticator runs against each origin. Ctrl-C ends it.
set -euo pipefail
out="${YAJNA_RUN_DIR:-$(cd "$(dirname "$0")" && pwd)}"
mkdir -p "$out"
tmp=$(mktemp -d)
trap 'kill $(jobs -p) 2>/dev/null; rm -rf "$tmp"' EXIT

ossl=$(nix build --no-link --print-out-paths --inputs-from . nixpkgs#openssl.dev nixpkgs#openssl.out nixpkgs#openssl.bin | sort)
dev=$(grep -- '-dev$' <<<"$ossl"); bin=$(grep -- '-bin$' <<<"$ossl"); lib=$(grep -v -- '-dev$\|-bin$' <<<"$ossl")
(cd spikes/18-passkeys && OPENSSL_INCLUDE_DIR=$dev/include OPENSSL_LIB_DIR=$lib/lib cargo build -q)
spike=spikes/18-passkeys/target/debug/passkeys-spike

# A throwaway CA and a leaf for localhost, never trusted by the system.
o=$bin/bin/openssl
$o req -x509 -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes -days 1 -subj /CN=spike-ca \
  -keyout "$tmp/ca.key" -out "$tmp/ca.pem" 2>/dev/null
$o req -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes -subj /CN=localhost \
  -keyout "$tmp/key.pem" -out "$tmp/leaf.csr" 2>/dev/null
printf 'subjectAltName=DNS:localhost\nextendedKeyUsage=serverAuth\n' > "$tmp/ext"
$o x509 -req -in "$tmp/leaf.csr" -CA "$tmp/ca.pem" -CAkey "$tmp/ca.key" -CAcreateserial -days 1 \
  -extfile "$tmp/ext" -out "$tmp/cert.pem" 2>/dev/null

$spike 127.0.0.1:7781 http://localhost:7781 2>"$out/http.log" &
$spike 127.0.0.1:7782 https://localhost:7782 "$tmp/cert.pem" "$tmp/key.pem" 2>"$out/https.log" &
sleep 1

{
  echo "## https://localhost:7782 against the throwaway CA"
  curl -sS --cacert "$tmp/ca.pem" -o /dev/null -w 'status %{http_code}, verify %{ssl_verify_result}\n' https://localhost:7782/
  echo "## the same without the CA (a browser that does not trust it)"
  curl -sS -o /dev/null https://localhost:7782/ 2>&1 || true
} > "$out/tls.txt"
cat "$out/tls.txt"
echo "serving; run drive.js against http://localhost:7781 and https://localhost:7782, then Ctrl-C"
wait
