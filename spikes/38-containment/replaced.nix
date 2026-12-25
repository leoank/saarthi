# P1 and P2: nix build --impure -f spikes/38-containment/replaced.nix -L --no-link
{ system ? "x86_64-linux" }:
let
  flake = builtins.getFlake "git+file://${toString ../..}";
  pkgs = import flake.inputs.nixpkgs { inherit system; };
in
pkgs.runCommand "replaced" { nativeBuildInputs = [ pkgs.bubblewrap ]; } ''
  mkdir -p h/dir; cd h
  for f in renamed removed dir/renamed; do echo "first" > $f; done
  mkfifo go
  bwrap --unshare-user --ro-bind /nix/store /nix/store --bind $PWD $PWD --ro-bind /dev/null $PWD/renamed --ro-bind /dev/null $PWD/removed \
    --tmpfs $PWD/dir --chdir $PWD -- ${pkgs.bash}/bin/bash -c '
      export PATH=${pkgs.coreutils}/bin
      look() { for f in renamed removed dir/renamed dir/later; do echo "INSIDE $1 $f: $(cat $f 2>&1)"; done; }
      look before; read _ < go; look after' &
  sleep 1
  echo second > new; mv new renamed; rm removed; echo second > removed
  echo second > new; mv new dir/renamed; echo second > dir/later
  echo > go; wait $!
  touch $out
''
