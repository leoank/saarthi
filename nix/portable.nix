# The three programs for a machine without Nix, as a release attaches them (ADR-0107): one archive a system, with
# THIRD-PARTY-NOTICES beside them.
#
# On Linux they are static, on musl, and need nothing of the machine but its kernel: zig is the C compiler and the linker, as
# it brings musl (EXP-20261225-cyez13). On macOS they are the usual build with OpenSSL linked in and the system's libiconv.
{
  pkgs,
  lib,
  crane,
  common, # what every build of the workspace shares
  deps,
  libtailscale,
  libghostty-vt,
  notices,
}:
let
  inherit (pkgs.stdenv) hostPlatform;
  arch = hostPlatform.parsed.cpu.name;
  bins = [ "saarthi" "saarthi-node" "saarthi-hub" ];
  cargoExtraArgs = "--locked " + lib.concatMapStringsSep " " (b: "--bin ${b}") bins;

  linux =
    let
      triple = "${arch}-unknown-linux-musl";
      target = "${arch}-linux-musl";
      # zig keeps a cache, which a build has no home for.
      zig = tool: pkgs.writeShellScript "zig-${lib.head (lib.splitString " " tool)}" ''
        export ZIG_GLOBAL_CACHE_DIR=''${ZIG_GLOBAL_CACHE_DIR:-$TMPDIR/zig} ZIG_LOCAL_CACHE_DIR=''${ZIG_LOCAL_CACHE_DIR:-$TMPDIR/zig}
        exec ${pkgs.zig}/bin/zig ${tool} "$@"
      '';
      cc = zig "cc -target ${target}";
      # nixpkgs' OpenSSL is for its glibc.
      openssl = pkgs.stdenv.mkDerivation {
        pname = "openssl-${target}";
        inherit (pkgs.openssl) version src;
        nativeBuildInputs = [ pkgs.perl ];
        configurePhase = ''
          patchShebangs .
          CC=${cc} AR=${zig "ar"} RANLIB=${zig "ranlib"} perl ./Configure linux-${arch} --prefix=$out --libdir=lib \
            --openssldir=/etc/ssl no-shared no-tests no-apps no-docs no-module no-dso no-engine
        '';
        enableParallelBuilding = true;
        installPhase = "make install_dev";
        dontFixup = true;
      };
      # Go is started by ours (portable/start.c). The two are joined to one object, as nothing refers to ours, and a linker
      # takes from an archive only what is referred to.
      goEntry = "_rt0_${hostPlatform.go.GOARCH}_lib";
      tailnet = libtailscale.overrideAttrs {
        pname = "libtailscale-${target}";
        nativeBuildInputs = libtailscale.nativeBuildInputs ++ [ pkgs.binutils ];
        preBuild = "export CC=${cc} AR=${zig "ar"}";
        dontFixup = true;
        postInstall = ''
          mkdir objects && cd objects && ar x $out/lib/libtailscale.a
          # No pipe: `grep -q` leaves at the first match, and by chance readelf still writes and is ended for it.
          readelf -SW go.o > sections
          grep -q ' \.init_array' sections || { echo "Go starts itself in another way now: see nix/portable/start.c"; exit 1; }
          objcopy --remove-section .init_array --remove-section .rela.init_array --globalize-symbol=${goEntry} go.o
          ${cc} -O2 -DGO_ENTRY=${goEntry} -c ${./portable/start.c} -o start.o
          ld -r go.o start.o -o both.o && mv both.o go.o && rm start.o
          rm $out/lib/libtailscale.a && ar rcs $out/lib/libtailscale.a *.o
        '';
      };
      toolchain = pkgs.rust-bin.stable.latest.minimal.override { targets = [ triple ]; };
      craneLib = (crane.mkLib pkgs).overrideToolchain toolchain;
      env = lib.toUpper (builtins.replaceStrings [ "-" ] [ "_" ] triple);
      zigbuild = removeAttrs common [ "LIBTAILSCALE_LIB_DIR" "LIBGHOSTTY_VT" ] // {
        pname = "saarthi-portable";
        nativeBuildInputs = common.nativeBuildInputs ++ [ pkgs.cargo-zigbuild ];
        # sqlx's macros link the build machine's own.
        buildInputs = [ pkgs.sqlite ];
        CARGO_BUILD_TARGET = triple;
        cargoBuildCommand = "cargo zigbuild --release --target ${triple}";
        inherit cargoExtraArgs;
        "${env}_OPENSSL_DIR" = openssl;
        "${env}_OPENSSL_STATIC" = "1";
        preBuild = "export HOME=$TMPDIR CARGO_ZIGBUILD_CACHE_DIR=$TMPDIR/zigbuild";
      };
    in
    craneLib.buildPackage (zigbuild // {
      # Built only, not checked before: cargo-zigbuild's environment differs, so libsqlite3-sys's script would run a second
      # time over the read-only file it copied from the store.
      cargoArtifacts = craneLib.buildDepsOnly (zigbuild // { cargoCheckCommand = "true"; });
      LIBTAILSCALE_LIB_DIR = "${tailnet}/lib";
      LIBGHOSTTY_VT = "${libghostty-vt.overrideAttrs (old: {
        pname = "libghostty-vt-${target}";
        buildPhase = builtins.replaceStrings [ "-Dcpu=baseline" ] [ "-Dcpu=baseline -Dtarget=${target}" ] old.buildPhase;
        dontFixup = true;
      })}";
      stripAllList = [ "bin" ];
    });

  darwin = (crane.mkLib pkgs).buildPackage (common // {
    pname = "saarthi-portable";
    cargoArtifacts = deps;
    inherit cargoExtraArgs;
    buildInputs = [ pkgs.sqlite ];
    OPENSSL_DIR = pkgs.pkgsStatic.openssl.dev;
    OPENSSL_LIB_DIR = "${lib.getLib pkgs.pkgsStatic.openssl}/lib";
    OPENSSL_STATIC = "1";
    nativeBuildInputs = common.nativeBuildInputs ++ [ pkgs.darwin.autoSignDarwinBinariesHook ];
    postInstall = ''
      for p in $out/bin/*; do
        for l in $(otool -L $p | grep -o '/nix/store/[^ ]*libiconv[^ ]*'); do
          install_name_tool -change $l /usr/lib/libiconv.2.dylib $p
        done
      done
    '';
  });

  programs = if hostPlatform.isDarwin then darwin else linux;
  name = if hostPlatform.isDarwin then "saarthi-macos-${hostPlatform.darwinArch}" else "saarthi-linux-${arch}";
  dir = "saarthi-${common.version}";
in
# Outside the store none of its libraries is there, so the build looks that none is asked for.
pkgs.runCommand "saarthi-portable-${common.version}" {
  nativeBuildInputs = lib.optional hostPlatform.isLinux pkgs.binutils ++ lib.optional hostPlatform.isDarwin pkgs.cctools;
  passthru = { inherit programs name; };
} ''
  mkdir -p $out ${dir}
  for b in ${toString bins}; do install -m 755 ${programs}/bin/$b ${dir}/; done
  install -m 644 ${notices} ${dir}/THIRD-PARTY-NOTICES
  for b in ${toString (map (b: "${dir}/${b}") bins)}; do
    ${if hostPlatform.isDarwin then ''
      if otool -L $b | tail -n +2 | grep /nix/store; then echo "$b needs the store"; exit 1; fi
    '' else ''
      if readelf -ld $b | grep -E 'INTERP|NEEDED'; then echo "$b is not static"; exit 1; fi
    ''}
  done
  tar --sort=name --mtime=@1 --owner=0 --group=0 --numeric-owner -c ${dir} | gzip -9n > $out/${name}.tar.gz
''
