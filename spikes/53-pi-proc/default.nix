# nix build -f spikes/53-pi-proc -L: a build on x86_64 Linux, as whose user everything in it runs.
{
  system ? "x86_64-linux",
}:
let
  pkgs =
    import (builtins.fetchTarball {
      url = "https://github.com/NixOS/nixpkgs/archive/8d8a7d3b8f6298758e3b752511ebc62f16a9f433.tar.gz";
      sha256 = "1mz5xmdcacss0a6bcsd6ldww45z30laaydbjgm3khrgk0bn1pzni";
    }) { inherit system; };
in
pkgs.runCommand "pi-proc" { nativeBuildInputs = [ pkgs.python3 pkgs.util-linux ]; } ''
  export HOME=$PWD/home
  mkdir -p $HOME $out
  cp ${./try.py} try.py; cp ${./lurk.py} lurk.py; cp ${../35-pi/model.py} model.py; cp ${../../crates/harness/src/pi/gate.js} gate.js
  PI=${pkgs.lib.getExe pkgs.pi-coding-agent} python3 try.py 2>&1 | tee $out/said
''
