# What phase F's experiments run with, from the flake's nixpkgs: nix build -f spikes/33-confinement/tools.nix <name>
# [--argstr system aarch64-linux].
{
  system ? builtins.currentSystem,
  sandhi ? "/Users/ank/workspace/repos/leoank/sandhi/main",
}:
let
  # As it is at that commit, whatever its working tree holds.
  sandhiSrc = builtins.fetchGit {
    url = "file://${sandhi}";
    rev = "b307505d2c7ecb98bae47496361c71c7c5fac258";
    allRefs = true;
  };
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
  # The programs of programs.py on the Mac; in the machine of vm.nix they are its own.
  programs = pkgs.buildEnv {
    name = "programs33";
    paths = with pkgs; [ curl git cargo rustc nodejs uv python3 nix cacert ];
    pathsToLink = [ "/bin" "/etc/ssl" ];
  };
  tun = pkgs.rustPlatform.buildRustPackage {
    pname = "tun33";
    version = "0";
    src = pkgs.runCommand "sandhi-with-tun33" { } ''
      cp -r ${sandhiSrc} $out
      chmod -R u+w $out
      cp ${./tun.rs} $out/crates/sandhi/examples/tun33.rs
    '';
    cargoLock.lockFile = "${sandhiSrc}/Cargo.lock";
    buildPhase = "cargo build --release --offline -p sandhi --features tun,dns --example tun33";
    installPhase = "install -D target/release/examples/tun33 $out/bin/tun";
    doCheck = false;
  };
}
