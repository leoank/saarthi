#!/usr/bin/env bash
# The phone's half: libtailscale for Android with sandhi's Go files beside saarthi's, and the
# core linked against it on sandhi's crate, with what android.patch adds and, first, without.
#   OUT=<scratch directory> spikes/20-tailnet-crate/run-3.sh     (inside `nix develop .#android`)
set -uo pipefail
here=$PWD/spikes/20-tailnet-crate; out=${OUT:?a scratch directory}; mkdir -p "$out"; out=$(cd "$out" && pwd)
rm -rf "$out/bare" "$out/phone"
"$here/tree.sh" "$out/bare"; ANDROID=1 "$here/tree.sh" "$out/phone"
echo "== libtailscale.so for Android with sandhi's three Go files"
lib=$(nix build --no-link --print-out-paths --impure --expr "
  let s = builtins.currentSystem; ours = builtins.getFlake \"git+file://$PWD?rev=$(git rev-parse HEAD)\";
      theirs = builtins.getFlake \"path:$out/phone/sandhi\"; in
  ours.packages.\${s}.libtailscale-android.overrideAttrs (o: {
    postPatch = o.postPatch + theirs.packages.\${s}.libtailscale.postPatch; })")/lib || exit 1
ls -l "$lib"/libtailscale.so "$LIBTAILSCALE_ANDROID_LIB_DIR"/libtailscale.so | awk '{print $5, $NF}'
nm=$(ls "$ANDROID_NDK_HOME"/toolchains/llvm/prebuilt/*/bin/llvm-nm | head -1)
"$nm" -D --defined-only "$lib/libtailscale.so" | awk '{print $3}' | sort > "$out/exported"
grep -hoE 'fn (tailscale_|Tsnet)[A-Za-z_]+' "$out/phone/saarthi/crates/sandhi-tailnet/src/ffi.rs" | awk '{print $2}' | sort -u |
  while read -r f; do grep -qx "$f" "$out/exported" && echo "exported: $f" || echo "MISSING: $f"; done | sort | uniq -c | awk '{print $2, $3}' | paste -sd' ' -
export LIBTAILSCALE_ANDROID_LIB_DIR=$lib
for t in bare phone; do
  echo "== the core on sandhi's crate, $t"
  # A target directory each: cargo takes one tree's crates for the other's.
  (cd "$out/$t/saarthi" && CARGO_TARGET_DIR=$out/target-android-$t cargo ndk -t arm64-v8a --platform 26 -o "$out/jni-$t" build --offline -p saarthi-core --release --lib 2>&1) |
    grep -E '^error|LIBTAILSCALE|undefined|cannot find|Finished' | cut -c1-200 | head -5
  so=$out/jni-$t/arm64-v8a/libsaarthi_core.so
  "${nm%nm}readelf" -d "$so" | grep NEEDED | grep -o 'lib[a-z]*\.so' | paste -sd' ' - | sed 's/^/needs: /'
done
"$nm" -D --undefined-only "$so" | grep -oE '(tailscale_|Tsnet)[A-Za-z_]+' | sort -u | paste -sd' ' -
