# THIRD-PARTY-NOTICES: what others wrote of the programs and the app, gathered from what they are built with, and the check
# that the file in the repository is this one. A licence outside nix/notices/about.toml's `accepted` fails the build.
{
  pkgs,
  lib,
  root, # the files of the repository that it reads
  src,
  cargoVendorDir,
  libtailscale,
}:
let
  # The modules in libtailscale on each system it is built for, and their licences, which Go vendors with them.
  go = libtailscale.overrideAttrs {
    pname = "libtailscale-modules";
    buildPhase = ''
      for t in linux/amd64 linux/arm64 darwin/arm64 android/arm64; do
        GOOS=''${t%/*} GOARCH=''${t#*/} go list -deps -f '{{with .Module}}{{if .Version}}{{.Path}} {{.Version}}{{end}}{{end}}' .
      done | sort -u > modules
    '';
    installPhase = ''
      mkdir $out && cp modules $out/ && cp -rL vendor $out/vendor
    '';
    dontFixup = true;
  };
  crates = pkgs.runCommand "saarthi-crates.json" {
    nativeBuildInputs = [ pkgs.cargo-about pkgs.cargo pkgs.rustc ];
  } ''
    export HOME=$TMPDIR CARGO_HOME=$TMPDIR/cargo
    cp -r ${src} src && chmod -R u+w src && cd src
    mkdir -p .cargo && cp ${cargoVendorDir}/config.toml .cargo/config.toml
    cargo about generate --workspace --all-features --frozen --fail --format json -c ${./notices/about.toml} > $out
  '';
  of = from: files: pkgs.runCommand "licences" { } ''
    mkdir -p $out x
    if [ -d ${from} ]; then cp -r ${from}/. x/; else tar -xf ${from} -C x --strip-components 1; fi
    ${lib.concatMapStringsSep "\n" (f: "cp x/${f} $out/${baseNameOf f}") files}
  '';
  zig = "${pkgs.zig_0_17}/lib/zig";
  # The packages of Ghostty's that libghostty-vt has in it, by what is in them, as their folders are named by hash.
  ghostty = pkgs.runCommand "ghostty-licences" { } ''
    mkdir $out
    for d in ${pkgs.ghostty.deps}/*/; do
      if [ -d "$d/hwy" ]; then cp "$d/LICENSE" $out/highway; fi
      if [ -d "$d/release/c" ]; then cp "$d/LICENSE" $out/wuffs; fi
    done
    cp ${pkgs.ghostty.deps}/uucode*/LICENSE.md $out/uucode
    test -f $out/highway -a -f $out/wuffs
  '';
  c = "C, C++ and Zig (the programs, the app's terminal)";
  fonts = "Typefaces (the app and the hub's page)";
  runtime = "Of the compilers' own (the programs)";
  others = [
    { section = c; name = "libghostty-vt"; inherit (pkgs.ghostty) version; licence = "MIT"; source = "https://github.com/ghostty-org/ghostty"; texts = [ "${pkgs.ghostty.src}/LICENSE" ]; }
    { section = c; name = "uucode"; version = ""; licence = "MIT AND Unicode-3.0"; source = "https://github.com/jacobsandlund/uucode"; texts = [ "${ghostty}/uucode" ]; }
    { section = c; name = "Highway"; version = ""; licence = "Apache-2.0"; source = "https://github.com/google/highway"; texts = [ "${ghostty}/highway" ]; }
    { section = c; name = "simdutf"; inherit (pkgs.simdutf) version; licence = "MIT OR Apache-2.0"; source = "https://github.com/simdutf/simdutf"; texts = [ "${pkgs.simdutf.src}/LICENSE-MIT" ]; }
    { section = c; name = "Wuffs"; version = ""; licence = "Apache-2.0 OR MIT"; source = "https://github.com/google/wuffs"; texts = [ "${ghostty}/wuffs" ]; }
    { section = c; name = "OpenSSL"; inherit (pkgs.openssl) version; licence = "Apache-2.0"; source = "https://github.com/openssl/openssl"; texts = [ "${of pkgs.openssl.src [ "LICENSE.txt" ]}/LICENSE.txt" ]; }
    { section = c; name = "SQLite"; version = ""; licence = "CC0-1.0"; source = "https://sqlite.org"; texts = [ ]; note = "SQLite's authors have dedicated its code to the public domain: https://sqlite.org/copyright.html"; }
    { section = c; name = "libtailscale"; version = libtailscale.src.rev; licence = "BSD-3-Clause"; source = "https://github.com/tailscale/libtailscale"; texts = [ "${libtailscale.src}/LICENSE" ]; }
    { section = runtime; name = "Go's runtime and standard library"; inherit (pkgs.go_1_27) version; licence = "BSD-3-Clause"; source = "https://go.dev"; texts = [ "${of pkgs.go_1_27.src [ "LICENSE" ]}/LICENSE" ]; }
    { section = runtime; name = "Rust's standard library"; inherit (pkgs.rustc) version; licence = "MIT OR Apache-2.0"; source = "https://github.com/rust-lang/rust"; texts = [ "${pkgs.rustPlatform.rustLibSrc}/stdarch/LICENSE-MIT" ]; }
    { section = runtime; name = "musl"; version = "";  licence = "MIT"; source = "https://musl.libc.org"; texts = [ "${zig}/libc/musl/COPYRIGHT" ]; }
    { section = runtime; name = "LLVM's libc++, libc++abi and libunwind"; version = ""; licence = "Apache-2.0 WITH LLVM-exception"; source = "https://github.com/llvm/llvm-project"; texts = [ "${zig}/libcxx/LICENSE.TXT" ]; }
    { section = runtime; name = "Zig's compiler_rt and standard library"; inherit (pkgs.zig_0_17) version; licence = "MIT"; source = "https://ziglang.org"; texts = [ "${of pkgs.zig_0_17.src [ "LICENSE" ]}/LICENSE" ]; }
    { section = fonts; name = "IBM Plex Mono, and SaarthiMono, a part of it under a name of its own"; version = ""; licence = "OFL-1.1"; source = "https://github.com/IBM/plex"; texts = [ "${root}/design/web/OFL-Plex.txt" ]; }
    { section = fonts; name = "Anek Devanagari"; version = ""; licence = "OFL-1.1"; source = "https://github.com/EkType/Anek"; texts = [ "${root}/design/web/OFL-Anek.txt" ]; }
    { section = fonts; name = "JetBrains Mono"; inherit (pkgs.jetbrains-mono) version; licence = "OFL-1.1"; source = "https://github.com/JetBrains/JetBrainsMono"; texts = [ "${pkgs.jetbrains-mono.src}/OFL.txt" ]; }
    { section = fonts; name = "JetBrains Mono's Nerd Font, with its icons"; inherit (pkgs.nerd-fonts.jetbrains-mono) version; licence = "OFL-1.1 AND MIT"; source = "https://github.com/ryanoasis/nerd-fonts"; texts = [ "${pkgs.ghostty.src}/vendor/nerd-fonts/LICENSE" ];
      note = "\n\nThe icons are from the sets that the Nerd Fonts name in https://github.com/ryanoasis/nerd-fonts/blob/master/license-audit.md, among them Codicons (Microsoft, CC-BY-4.0) and Font Awesome Free (Fonticons, OFL-1.1 and CC-BY-4.0), changed in size and place."; }
  ];
  gathered = pkgs.writeText "gathered.json" (builtins.toJSON {
    about = ./notices/about.toml;
    android = ./notices/android.json;
    inherit crates;
    go = { vendor = "${go}/vendor"; modules = "${go}/modules"; };
    root = "${root}";
    inherit others;
  });
in
rec {
  notices = pkgs.runCommand "THIRD-PARTY-NOTICES" { nativeBuildInputs = [ pkgs.python3 ]; passthru = { inherit crates go gathered; }; } ''
    PYTHONDONTWRITEBYTECODE=1 python3 ${./notices}/notices.py ${gathered} $out
  '';
  check = pkgs.runCommand "saarthi-notices" { } ''
    diff -q ${notices} ${root}/THIRD-PARTY-NOTICES || {
      echo "THIRD-PARTY-NOTICES is not what is built with now: nix build .#notices && cp result THIRD-PARTY-NOTICES" >&2; exit 1; }
    touch $out
  '';
}
