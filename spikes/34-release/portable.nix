# EXP-20261225-cyez13: saarthi's three programs for Linux machines without Nix, in the experiment's candidates:
#   nix build -f spikes/34-release/portable.nix --argstr system x86_64-linux <a|b|c|d>
# zig is the C compiler and the linker for all that is not Rust, as it brings musl and every glibc's symbols.
{
  system,
  flake ? builtins.getFlake "git+file://${toString ../..}",
}:
let
  pkgs = import flake.inputs.nixpkgs {
    inherit system;
    overlays = [ flake.inputs.rust-overlay.overlays.default ];
  };
  inherit (pkgs) lib;
  ours = flake.packages.${system};
  arch = pkgs.stdenv.hostPlatform.parsed.cpu.name;

  mk =
    {
      libc, # zig's name for it
      rust, # Rust's
      floor ? "", # the oldest glibc
      shim ? false, # Go is started by argv.c
      grow ? false, # which also grows the main thread's stack
    }:
    let
      zigTarget = "${arch}-linux-${libc}${floor}";
      zig = tool: name: pkgs.writeShellScript name ''
        export ZIG_GLOBAL_CACHE_DIR=''${ZIG_GLOBAL_CACHE_DIR:-$TMPDIR/zig} ZIG_LOCAL_CACHE_DIR=''${ZIG_LOCAL_CACHE_DIR:-$TMPDIR/zig}
        exec ${pkgs.cargo-zigbuild.zig or pkgs.zig}/bin/zig ${tool} "$@"
      '';
      cc = zig "cc -target ${zigTarget}" "cc";
      ar = zig "ar" "ar";
      ranlib = zig "ranlib" "ranlib";

      openssl = pkgs.stdenv.mkDerivation {
        pname = "openssl-${zigTarget}";
        inherit (pkgs.openssl) version src;
        nativeBuildInputs = [ pkgs.perl ];
        configurePhase = ''
          patchShebangs .
          CC=${cc} AR=${ar} RANLIB=${ranlib} perl ./Configure linux-${arch} --prefix=$out --libdir=lib --openssldir=/etc/ssl \
            no-shared no-tests no-apps no-docs no-module no-dso no-engine
        '';
        enableParallelBuilding = true;
        installPhase = "make install_dev";
        dontFixup = true;
      };

      libtailscale = ours.libtailscale.overrideAttrs (old: {
        pname = "libtailscale-${zigTarget}";
        preBuild = "export CC=${cc} AR=${ar}";
        dontFixup = true;
        postInstall = lib.optionalString shim ''
          entry=_rt0_${if arch == "x86_64" then "amd64" else "arm64"}_lib
          mkdir objects && cd objects && ${pkgs.binutils-unwrapped}/bin/ar x $out/lib/libtailscale.a
          ${pkgs.binutils-unwrapped}/bin/objcopy --remove-section .init_array --remove-section .rela.init_array \
            --globalize-symbol=$entry go.o
          ${cc} -O2 ${lib.optionalString grow "-DGROW_STACK"} -DGO_ENTRY=$entry -c ${./argv.c} -o argv.o
          # One object with Go's, as nothing refers to argv.o and a linker takes from an archive what is referred to. The
          # first runs of b and d were without it: Go was not started at all, which --version does not tell.
          ${pkgs.binutils-unwrapped}/bin/ld -r go.o argv.o -o both.o && mv both.o go.o && rm argv.o
          rm $out/lib/libtailscale.a && ${ar} rcs $out/lib/libtailscale.a *.o
        '';
      });

      libghostty-vt = ours.libghostty-vt.overrideAttrs (old: {
        pname = "libghostty-vt-${zigTarget}";
        buildPhase = builtins.replaceStrings [ "-Dcpu=baseline" ] [ "-Dcpu=baseline -Dtarget=${zigTarget}" ] old.buildPhase;
        dontFixup = true;
      });

      triple = "${arch}-unknown-linux-${rust}";
      toolchain = pkgs.rust-bin.stable.latest.minimal.override { targets = [ triple ]; };
      craneLib = (flake.inputs.crane.mkLib pkgs).overrideToolchain toolchain;
      common = {
        pname = "saarthi-${zigTarget}";
        inherit (ours.saarthi) version src cargoVendorDir;
        strictDeps = true;
        doCheck = false;
        nativeBuildInputs = [ pkgs.cargo-zigbuild pkgs.pkg-config ];
        # sqlx's macros link the build machine's own.
        buildInputs = [ pkgs.sqlite ];
        CARGO_BUILD_TARGET = triple;
        cargoBuildCommand = "cargo zigbuild --release --target ${triple}${floor}";
        cargoExtraArgs = "--locked --bin saarthi --bin saarthi-node --bin saarthi-hub";
        "${lib.toUpper (builtins.replaceStrings [ "-" ] [ "_" ] triple)}_OPENSSL_DIR" = openssl;
        "${lib.toUpper (builtins.replaceStrings [ "-" ] [ "_" ] triple)}_OPENSSL_STATIC" = "1";
        preBuild = "export HOME=$TMPDIR CARGO_ZIGBUILD_CACHE_DIR=$TMPDIR/zigbuild";
      };
      # Built only, not checked before: cargo-zigbuild's environment differs, so libsqlite3-sys's script would run a second
      # time over the read-only file it copied from the store.
      deps = craneLib.buildDepsOnly (common // { cargoCheckCommand = "true"; });
      built = craneLib.buildPackage (common // {
        cargoArtifacts = deps;
        LIBTAILSCALE_LIB_DIR = "${libtailscale}/lib";
        LIBGHOSTTY_VT = "${libghostty-vt}";
        # nothing of the store's: no rpath, no loader; symbols out
        dontPatchELF = true;
        stripAllList = [ "bin" ];
        passthru = { inherit openssl libtailscale libghostty-vt deps; };
      });
    in
    built
    // {
      # What Cedar says with this libc: cedar/main.rs as a program of the hub's crate, run where it is built.
      cedar = craneLib.mkCargoDerivation (common // {
        cargoArtifacts = deps;
        pname = "cedar-${zigTarget}";
        LIBTAILSCALE_LIB_DIR = "${libtailscale}/lib";
        LIBGHOSTTY_VT = "${libghostty-vt}";
        buildPhaseCargoCommand = ''
          mkdir -p crates/hub/examples && cp ${./cedar/main.rs} crates/hub/examples/cedar.rs
          sed -i '/^\[dependencies\]/a stacker = "0.1"' crates/hub/Cargo.toml
          sed -i '/^name = "saarthi-hub"/,/^\[\[/s/^ "sqlx",/ "sqlx",\n "stacker",/' Cargo.lock
          cargo zigbuild --release --target ${triple}${floor} --offline -p saarthi-hub --example cedar
          target/${triple}/release/examples/cedar | tee said || true
        '';
        installPhaseCommand = "cp said $out";
        doInstallCargoArtifacts = false;
      });
    };
in
{
  a = mk { libc = "musl"; rust = "musl"; };
  b = mk { libc = "musl"; rust = "musl"; shim = true; };
  # b, after its first run
  d = mk { libc = "musl"; rust = "musl"; shim = true; grow = true; };
  c = mk { libc = "gnu"; rust = "gnu"; floor = ".2.28"; };
}
