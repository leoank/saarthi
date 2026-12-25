# What phase F's experiments run with, from the flake's nixpkgs: nix build -f spikes/33-confinement/tools.nix <name>
# [--argstr system aarch64-linux].
{
  system ? builtins.currentSystem,
}:
let
  flake = builtins.getFlake "git+file://${toString ../..}";
  pkgs = import flake.inputs.nixpkgs {
    inherit system;
    config.allowUnfreePredicate = p: (p.pname or "") == "claude-code";
  };
in
{
  inherit pkgs;
  box = pkgs.rustPlatform.buildRustPackage {
    pname = "box";
    version = "0";
    src = pkgs.lib.fileset.toSource {
      root = ./box;
      fileset = pkgs.lib.fileset.unions [ ./box/Cargo.toml ./box/Cargo.lock ./box/src ];
    };
    cargoLock.lockFile = ./box/Cargo.lock;
    doCheck = false;
  };
  grpcurl = pkgs.grpcurl;
}
