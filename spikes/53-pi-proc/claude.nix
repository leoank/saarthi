# nix build -f spikes/53-pi-proc/claude.nix -L: as default.nix, with Claude Code and Codex.
{
  system ? "x86_64-linux",
}:
let
  pkgs =
    import (builtins.fetchTarball {
      url = "https://github.com/NixOS/nixpkgs/archive/8d8a7d3b8f6298758e3b752511ebc62f16a9f433.tar.gz";
      sha256 = "1mz5xmdcacss0a6bcsd6ldww45z30laaydbjgm3khrgk0bn1pzni";
    }) { inherit system; config.allowUnfree = true; };
in
pkgs.runCommand "claude-proc" { nativeBuildInputs = [ pkgs.python3 pkgs.util-linux pkgs.git pkgs.which ]; } ''
  export HOME=$PWD/home
  mkdir -p $HOME $out
  cp ${./claude.py} claude.py; cp ${../35-pi/model.py} model.py
  CLAUDE=${pkgs.lib.getExe pkgs.claude-code} CODEX=${pkgs.lib.getExe pkgs.codex} python3 claude.py 2>&1 | tee $out/said
''
