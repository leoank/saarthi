# The agents of phase E's experiments, from one commit of nixpkgs: the flake's own had Pi 1.6.0 on 2026-12-25.
# nix build -f spikes/35-pi/tools.nix <name> [--argstr system …]
{
  system ? builtins.currentSystem,
}:
let
  pkgs =
    import (builtins.fetchTarball {
      url = "https://github.com/NixOS/nixpkgs/archive/8d8a7d3b8f6298758e3b752511ebc62f16a9f433.tar.gz";
      sha256 = "1mz5xmdcacss0a6bcsd6ldww45z30laaydbjgm3khrgk0bn1pzni";
    }) { inherit system; };
in
{
  pi = pkgs.pi-coding-agent;
  inherit (pkgs)
    codex
    codex-acp
    gemini-cli
    opencode
    ;
}
