# The protos do not break what the last release speaks (buf breaking): its protos, from the tag, against these.
{ pkgs, protos }:
let
  # The last released tag. Moved to a new tag by the commit after it; release.yml refuses a tag while this names
  # another than the one before it.
  released = "v0.29.1";
  hash = "sha256-LRfm0YqplbhmJ6Q1pNu0SEJ85rWp/gvOJKowhDGKiPk=";
  # What the next release breaks on purpose, by directory; emptied when `released` moves. Now the cut-over of 0.30.0
  # (docs/cleanup-plan.md, section 13): events and the node's link are v2, and control v1 speaks of both. The v2 packages
  # are in no release yet, so nothing holds them.
  broken = [ "saarthi/control/v1" "saarthi/event/v1" "saarthi/node/v1" ];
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
