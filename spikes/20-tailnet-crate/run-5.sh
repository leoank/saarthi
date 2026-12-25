#!/usr/bin/env bash
# The app on sandhi's crate, for a phone: a debug APK, after run-3.sh has made its tree.
#   OUT=<run-3's scratch directory> spikes/20-tailnet-crate/run-5.sh   (inside `nix develop .#android`)
set -euo pipefail
out=$(cd "${OUT:?the scratch directory of run-3.sh}" && pwd)
LIBTAILSCALE_ANDROID_LIB_DIR=$(nix build --no-link --print-out-paths --impure --expr "
  let s = builtins.currentSystem; ours = builtins.getFlake \"git+file://$PWD?rev=$(git rev-parse HEAD)\";
      theirs = builtins.getFlake \"path:$out/phone/sandhi\"; in
  ours.packages.\${s}.libtailscale-android.overrideAttrs (o: {
    postPatch = o.postPatch + theirs.packages.\${s}.libtailscale.postPatch; })")/lib
export LIBTAILSCALE_ANDROID_LIB_DIR
cd "$out/phone/saarthi/android"
gradle --console=plain assembleDebug 2>&1 | grep -E '^BUILD|error:|FAILED|wrong' || true
ls -l "$PWD"/app/build/outputs/apk/debug/*.apk
unzip -l app/build/outputs/apk/debug/*.apk | grep 'lib/'
