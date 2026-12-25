#!/usr/bin/env bash
# Signs the app's release build: sign-app.sh <unsigned.apk> <signed.apk>, with KEYSTORE (a PKCS#12 file in base64), PASSWORD
# (its and its one key's) and CERTIFICATE (the SHA-256 the signed app must have, so that a phone takes it as an update).
# Prints `signed=yes`, or `signed=no` when there is no key. Needs apksigner of the SDK's build tools, 35.
set -euo pipefail
[ -n "${KEYSTORE:-}" ] || { echo "no key in this environment: the release has no app" >&2; echo "signed=no"; exit 0; }
: "${PASSWORD:?}" "${CERTIFICATE:?}"
tools=$(find "${ANDROID_HOME:?}/build-tools" -maxdepth 1 -name '35.*' | sort -V | tail -1)
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
(umask 077 && printf %s "$KEYSTORE" | base64 -d > "$dir/key.p12")
mkdir -p "$(dirname "$2")"
"$tools/zipalign" -P 16 -f 4 "$1" "$dir/aligned.apk" >&2
"$tools/apksigner" sign --ks "$dir/key.p12" --ks-type PKCS12 --ks-pass env:PASSWORD --out "$2" "$dir/aligned.apk" >&2
rm -f "$2.idsig"
has=$("$tools/apksigner" verify --min-sdk-version 26 --print-certs "$2" | sed -n 's/.*certificate SHA-256 digest: //p')
[ "$has" = "$(printf %s "$CERTIFICATE" | tr -d ': ' | tr A-F a-f)" ] || { echo "the app is signed by $has, not by the key it must be" >&2; rm -f "$2"; exit 1; }
echo "signed=yes"
