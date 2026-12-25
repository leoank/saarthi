# EXP-20261225-cyez13: stack.c on a Linux builder, with musl as the candidates have it and with glibc.
{ system, flake ? builtins.getFlake "git+file://${toString ../..}" }:
let pkgs = flake.inputs.nixpkgs.legacyPackages.${system}; in
pkgs.runCommandCC "stack" { nativeBuildInputs = [ pkgs.zig ]; } ''
  export ZIG_GLOBAL_CACHE_DIR=$TMPDIR/zig
  uname -r > $out; ulimit -s >> $out
  zig cc -target ${pkgs.stdenv.hostPlatform.parsed.cpu.name}-linux-musl -O2 ${./stack.c} -o musl && { echo musl; ./musl; } >> $out
  $CC -O2 ${./stack.c} -o glibc && { echo glibc; ./glibc; } >> $out
''
