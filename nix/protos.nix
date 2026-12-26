# The protos do not break what the last release speaks (buf breaking): its protos, from the tag, against these.
{ pkgs, protos }:
let
  # The last released tag. Moved to a new tag by the commit after it; release.yml refuses a tag while this names
  # another than the one before it.
  released = "v0.30.0";
  hash = "sha256-UrHDQRO4i6RNFrC6GEBdb9vkkPGiXjJehjAygItDAEg=";
  # What the next release breaks on purpose, by directory; emptied when `released` moves.
  broken = [ ];
  before = pkgs.fetchgit {
    url = "https://github.com/leoank/saarthi";
    rev = "refs/tags/${released}";
    sparseCheckout = [ "crates/proto/proto" ];
    inherit hash;
  };
in
pkgs.runCommand "saarthi-protos" {
  nativeBuildInputs = [ pkgs.buf ];
  passthru = { inherit released; };
} ''
  export HOME=$TMPDIR
  cp -r ${before}/crates/proto/proto before
  chmod -R u+w before
  ${pkgs.lib.concatMapStringsSep "\n" (d: "rm -r before/${d}") broken}
  mkdir now && cd now && cp -r ${protos}/* .
  buf breaking . --against ../before --config '{"version": "v2", "breaking": {"use": ["PACKAGE"]}}'
  touch $out
''
