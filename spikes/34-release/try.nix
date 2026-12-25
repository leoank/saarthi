# EXP-20261225-cyez13: try.py in a build on a Linux builder, whose store the containers do not see:
#   nix build -f spikes/34-release/try.nix --argstr system x86_64-linux --argstr candidate b --argstr what list
# `programs` in place of the candidate's build tries any other set of the three.
{
  system,
  candidate,
  what,
  again ? "0",
  flake ? builtins.getFlake "git+file://${toString ../..}",
  programs ? "${(import ./portable.nix { inherit system flake; }).${candidate}}/bin",
}:
let
  pkgs = flake.inputs.nixpkgs.legacyPackages.${system};
  inherit (pkgs) lib;
  images = import ./images.nix { inherit pkgs; };
  chosen = {
    list = builtins.attrNames images;
    tailnet = [ "debian-stable" "alpine" ];
    rate = [ "ubuntu-2004" ];
  };
  each = map (i: "${i}=${images.${i}}") chosen.${what};
in
pkgs.runCommand "try-${candidate}-${what}-${again}" {
  nativeBuildInputs = [ pkgs.python3 pkgs.bubblewrap pkgs.openssl pkgs.headscale pkgs.binutils pkgs.util-linux pkgs.iproute2 ];
} ''
  { echo "candidate ${candidate} on ${system}, kernel $(uname -r)"
    for p in ${programs}/*; do
      echo "$(basename $p) $(stat -c %s $p) $(readelf -l $p | grep -o 'interpreter: [^]]*' || echo static) $(readelf -d $p | grep NEEDED | sed 's/.*\[\(.*\)\]/\1/' | tr '\n' ' ') $(readelf -V $p | grep -o 'GLIBC_[0-9.]*' | sort -uV | tail -1)"
    done
    echo "names the store: $(grep -l /nix/store ${programs}/* | tr '\n' ' ')"
    echo "tar.gz: $(tar -C ${programs} -cz . | wc -c), tar.zst: $(tar -C ${programs} -c . | ${pkgs.zstd}/bin/zstd -19 -T0 | wc -c)"
  } > $out
  export HOME=$TMPDIR
  export OUTER_NET=$(readlink /proc/self/ns/net)
  unshare --map-root-user --net bash ${./net.sh} ${lib.optionalString (what == "tailnet") "bash ${./headscale.sh} $TMPDIR/hs"} \
    python3 -u ${./try.py} ${programs} ${what} ${toString each} 2>&1 | tee -a $out || echo "try.py stopped" >> $out
''
