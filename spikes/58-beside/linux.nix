# EXP-20261229-92dmrt: the traps on Linux, in a build, which has no network and nothing of anybody's.
# nix build -f spikes/58-beside/linux.nix [--argstr system aarch64-linux] [--arg run true] -L; with `run` through our own `saarthi run`.
{
  system ? "x86_64-linux",
  run ? false,
  plain ? false,
}:
let
  flake = builtins.getFlake "git+file://${toString ../..}";
  pkgs = import flake.inputs.nixpkgs { inherit system; };
  # As it is released: the package would have the system's nixpkgs decide on the version.
  released = {
    x86_64-linux = {
      of = "linux-x64";
      hash = "sha256-kN5PMn45t1DZWS9cUlSzmPQ7XbxvqpHcaItwBpZu1+U=";
    };
    aarch64-linux = {
      of = "linux-arm64";
      hash = "sha256-VRk8OexR3RxGKbaXF3YfHOT/L6HxGfjZ2Z5aI8J1Ru8=";
    };
  }.${system};
  claude = pkgs.stdenv.mkDerivation {
    name = "claude-code-2.1.354";
    src = pkgs.fetchurl {
      url = "https://downloads.claude.ai/claude-code-releases/2.1.354/${released.of}/claude";
      inherit (released) hash;
    };
    nativeBuildInputs = [ pkgs.autoPatchelfHook ];
    dontUnpack = true;
    dontStrip = true;
    installPhase = "install -Dm755 $src $out/bin/claude";
  };
in
pkgs.runCommand "claude-traps${pkgs.lib.optionalString run "-run"}"
  {
    nativeBuildInputs = [
      pkgs.python3
      pkgs.git
      pkgs.procps
      pkgs.which
    ];
  }
  ''
    export HOME=$PWD/home YAJNA_RUN_DIR=$PWD/out SPIKE_DIR=/tmp DISABLE_AUTOUPDATER=1
    mkdir -p $HOME $out out
    cp -r ${../.} spikes && chmod -R u+w spikes && cd spikes/58-beside
    export CLAUDE=${claude}/bin/claude ${pkgs.lib.optionalString run "BIN=${flake.packages.${system}.saarthi}/bin"}
    python3 -u traps.py ${pkgs.lib.optionalString run "run"} ${pkgs.lib.optionalString plain "plain"} 2>&1 | tee $out/said
  ''
