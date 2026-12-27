{
  description = "saarthi - Guiding agents to victory (PRJ-0001)";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    flake-parts.url = "github:hercules-ci/flake-parts";
    flake-parts.inputs.nixpkgs-lib.follows = "nixpkgs";
    # A Rust toolchain with the Android targets' standard library, which nixpkgs' rustc
    # lacks; used by the android shell only (ADR-0024).
    rust-overlay.url = "github:oxalica/rust-overlay";
    rust-overlay.inputs.nixpkgs.follows = "nixpkgs";
    # The yajna CLI for the notebook under notes/ (github:leoank/yajna).
    yajna.url = "github:leoank/yajna";
    yajna.inputs.nixpkgs.follows = "nixpkgs";
    # Builds the workspace's dependencies in a derivation of their own, shared by the
    # packages and the tests, so a change to saarthi rebuilds saarthi alone (yajna's
    # EXP-20261218-crmb4p).
    crane.url = "github:ipetkov/crane";
  };

  outputs = inputs@{ flake-parts, ... }:
    flake-parts.lib.mkFlake { inherit inputs; } {
      systems = [ "aarch64-darwin" "x86_64-darwin" "x86_64-linux" "aarch64-linux" ];

      # The hub (NixOS) and node (home-manager) modules; this repo is their source of truth
      # (ADR-0041). Each defaults to this flake's package for the host's system.
      flake = let
        module = file: { _file = file; imports = [ (import file inputs.self) ]; };
      in {
        nixosModules.saarthi-hub = module ./nix/hub-module.nix;
        homeModules.saarthi-node = module ./nix/node-module.nix;
      };

      perSystem = { config, system, lib, ... }:
        let
          # The Android SDK is unfree: its licence is accepted here, and only its components
          # may be unfree, under the names androidenv gives them (ADR-0024).
          androidComponents = [ "build-tools" "cmake" "cmdline-tools" "emulator" "ndk"
                                "platform-tools" "platforms" "tools" ];
          pkgs = import inputs.nixpkgs {
            inherit system;
            overlays = [ inputs.rust-overlay.overlays.default ];
            config = {
              android_sdk.accept_license = true;
              allowUnfreePredicate = pkg:
                let n = lib.getName pkg; in
                lib.hasPrefix "android-sdk-" n || lib.hasPrefix "system-image-" n
                || builtins.elem n androidComponents;
            };
          };
          android = pkgs.androidenv.composeAndroidPackages {
            platformVersions = [ "35" ];
            buildToolsVersions = [ "35.0.0" ];
            includeNDK = true;
            includeEmulator = true;
            includeSystemImages = true;
            systemImageTypes = [ "google_apis" ];
            abiVersions = [ "arm64-v8a" ];
          };
          sdk = "${android.androidsdk}/libexec/android-sdk";
          # The Pi and the Codex that the tests run: nixpkgs' own are older than what the node takes. On a machine they are the user's.
          inherit (import ./spikes/35-pi/tools.nix { inherit system; }) pi codex;
          rustAndroid = pkgs.rust-bin.stable.latest.default.override {
            extensions = [ "rust-src" "clippy" "rustfmt" ];
            targets = [ "aarch64-linux-android" ];
          };

          # libtailscale as a static archive for the tailnet crate (ADR-0015, ADR-0048).
          # `ac7ed43` marks the descriptors it hands out close-on-exec, so a spawned
          # session never inherits a tailnet connection ([[EXP-20261112-rq8kgc]]). Bump
          # the Go attribute with the rev when its go.mod moves.
          libtailscale = pkgs.buildGo127Module {
            pname = "libtailscale";
            version = "0-unstable-2026-10-30";
            src = pkgs.fetchFromGitHub {
              owner = "tailscale";
              repo = "libtailscale";
              rev = "ac7ed43af14e19e1c1810ee9f8319872c6beb412";
              hash = "sha256-K8QGeCyKBcYqBt9O192QpQ4EFRjgiPPE5djD+jyoM3M=";
            };
            vendorHash = "sha256-1Y21dNgCNMfVQvZN6k66GHvgdZo8lle5J8B5UES2Ryg=";
            env.CGO_ENABLED = "1";
            # A `package main` with cgo exports, built as a c-archive.
            buildPhase = ''
              runHook preBuild
              go build -buildvcs=false -buildmode=c-archive -o libtailscale.a .
              runHook postBuild
            '';
            installPhase = ''
              runHook preInstall
              install -Dm644 libtailscale.a $out/lib/libtailscale.a
              install -Dm644 tailscale.h $out/include/tailscale.h
              runHook postInstall
            '';
            doCheck = false;
          };

          # The same library for the phone's client core (ADR-0016): cgo through the NDK's
          # clang for arm64 Android at the app's minSdk. Go builds no c-archive for
          # Android, so it is a shared library the app ships beside the core
          # ([[EXP-20261113-1h4ztf]]).
          libtailscale-android = libtailscale.overrideAttrs (old: {
            pname = "libtailscale-android";
            # The app sandbox denies netlink, so the interfaces come from getifaddrs.
            postPatch = (old.postPatch or "") + ''
              cp ${./nix/libtailscale-android.go} android_interfaces.go
            '';
            env = old.env // {
              GOOS = "android";
              GOARCH = "arm64";
            };
            buildPhase = ''
              runHook preBuild
              # The stdenv sets CC to its own compiler and points compilers at the macOS
              # SDK; cgo needs the NDK's clang, which brings its own sysroot.
              unset SDKROOT DEVELOPER_DIR CPATH C_INCLUDE_PATH LIBRARY_PATH NIX_CFLAGS_COMPILE NIX_LDFLAGS
              export CC=${sdk}/ndk/${android.ndk-bundle.version}/toolchains/llvm/prebuilt/${if pkgs.stdenv.buildPlatform.isDarwin then "darwin" else "linux"}-x86_64/bin/aarch64-linux-android26-clang
              go build -buildvcs=false -buildmode=c-shared -ldflags='-s -w -extldflags=-Wl,-soname,libtailscale.so' -o libtailscale.so .
              runHook postBuild
            '';
            installPhase = ''
              runHook preInstall
              install -Dm644 libtailscale.so $out/lib/libtailscale.so
              install -Dm644 tailscale.h $out/include/tailscale.h
              runHook postInstall
            '';
            # An Android ELF: the host's strip and patchelf have no business with it.
            dontFixup = true;
          });

          # libghostty-vt, Ghostty's terminal state library, for the app's terminal screen
          # (ADR-0054): built with Zig for arm64 Android at the app's minSdk, from nixpkgs'
          # Ghostty source and Zig dependency cache, unpatched ([[EXP-20261114-raqjf0]],
          # RUN-20261114-s2jk7j). The app links its static archive into libvtjni.so.
          libghostty-vt-android = pkgs.stdenv.mkDerivation {
            pname = "libghostty-vt-android";
            inherit (pkgs.ghostty) version src;
            nativeBuildInputs = [ pkgs.zig_0_17 ];
            dontConfigure = true;
            dontSetZigDefaultFlags = true;
            # An Android ELF: the host's strip and patchelf have no business with it.
            dontFixup = true;
            buildPhase = ''
              runHook preBuild
              export ZIG_GLOBAL_CACHE_DIR=$TMPDIR/zig-global
              export ANDROID_NDK_HOME=${sdk}/ndk/${android.ndk-bundle.version}
              zig build \
                --system ${pkgs.ghostty.deps} \
                --cache-dir $TMPDIR/zig-cache \
                --prefix $out \
                -Demit-lib-vt=true \
                -Dapp-runtime=none \
                -Demit-xcframework=false \
                -Dversion-string=${pkgs.ghostty.version} \
                -Doptimize=ReleaseFast \
                -Dtarget=aarch64-linux-android.26
              runHook postBuild
            '';
            installPhase = "true";
          };

          # The same library for the machine itself, for the node's shell holder, which keeps
          # each shell's screen and writes it out to a client that attaches (ADR-0078).
          # For any processor of its kind, not the build machine's own: the archive brings a
          # memcpy that the whole program then uses, and one built with AVX-512 stopped
          # `saarthi --help` with an illegal instruction on a runner without it.
          libghostty-vt = pkgs.stdenv.mkDerivation {
            pname = "libghostty-vt";
            inherit (pkgs.ghostty) version src;
            # On macOS the build joins its archives with Apple's libtool, from cctools.
            nativeBuildInputs = [ pkgs.zig_0_17 ] ++ lib.optionals pkgs.stdenv.hostPlatform.isDarwin [ pkgs.cctools ];
            dontConfigure = true;
            dontSetZigDefaultFlags = true;
            buildPhase = ''
              runHook preBuild
              export ZIG_GLOBAL_CACHE_DIR=$TMPDIR/zig-global
              zig build \
                --system ${pkgs.ghostty.deps} \
                --cache-dir $TMPDIR/zig-cache \
                --prefix $out \
                -Demit-lib-vt=true \
                -Dapp-runtime=none \
                -Demit-xcframework=false \
                -Dversion-string=${pkgs.ghostty.version} \
                -Dcpu=baseline \
                -Doptimize=ReleaseFast
              runHook postBuild
            '';
            installPhase = "true";
          };

          # The hub's, the node's and the app's one version (`cargo xtask bump`).
          version = (lib.importTOML ./Cargo.toml).workspace.package.version;

          # The workspace source, shared by the checks and the binary packages:
          # spikes/, docs/ and android/ stay out of it, but for the app's demo
          # recording, which the core's tests read, the guide's page on moving a
          # hub, whose commands the hub's run, and the app's copies of the design
          # tokens, which xtask's test holds to design/ (ADR-0097).
          saarthiSrc = lib.fileset.toSource {
            root = ./.;
            fileset = lib.fileset.unions [
              ./Cargo.toml
              ./Cargo.lock
              ./crates
              ./design/tokens.json
              ./design/tokens.css
              ./design/web
              ./android/app/src/main/assets/demo.json
              ./docs/guide/src/setup/hub.md
              ./docs/guide/src/setup/new-record.md
              ./docs/guide/src/setup/to-0.31.md
              ./docs/guide/src/reference/json.md
              ./docs/guide/src/using/verbs.md
              ./spikes/35-pi/model.py
              ./android/app/src/main/res/values/tokens.xml
              ./android/ui/src/main/java/me/leoank/saarthi/Tokens.kt
            ];
          };
          # The workspace's build with crane: what everything shares, then the dependencies
          # alone, built once for both packages and the tests.
          craneLib = inputs.crane.mkLib pkgs;
          # crane vendors each crate as a symlink into the store; uniffi_bindgen's askama
          # templates find their config through `..` from a canonical path, which a symlink
          # breaks, so the vendored sources are copied with the links resolved.
          vendor = craneLib.vendorCargoDeps { src = saarthiSrc; };
          cargoVendorDir = pkgs.runCommand "saarthi-vendor" { } ''
            cp -rL ${vendor} $out
            chmod -R u+w $out
            substituteInPlace $out/config.toml --replace-fail ${vendor} $out
          '';
          common = {
            inherit cargoVendorDir;
            pname = "saarthi";
            inherit version;
            src = saarthiSrc;
            strictDeps = true;
            nativeBuildInputs = [ pkgs.pkg-config ];
            # sqlx's query macros link the system sqlite on the build host (the hub's
            # own copy is bundled); the macOS SDK stopped providing it in nixpkgs. The
            # hub's passkeys (webauthn-rs, ADR-0082) link openssl.
            buildInputs = [ pkgs.sqlite pkgs.openssl ];
            LIBTAILSCALE_LIB_DIR = "${libtailscale}/lib";
            # The shell holder's screen (ADR-0078), linked into the node.
            LIBGHOSTTY_VT = "${libghostty-vt}";
            # Tests run in checks.workspace, not in the packages.
            doCheck = false;
          };
          deps = craneLib.buildDepsOnly common;
          # A check leaves nothing behind: crane would keep its target directory, 1.5 GB for the
          # tests, which nothing builds on and which would push the dependencies out of CI's cache.
          noArtifacts = { doInstallCargoArtifacts = false; };
          # The same in the dev profile, for the tests and clippy.
          devDeps = craneLib.buildDepsOnly (common // { doCheck = true; CARGO_PROFILE = "dev"; });
          # Release binaries of the workspace: `bins`, the first the package's main program.
          # The hub's `saarthi-hub` is built on its own so its closure holds only its
          # dependency graph; `saarthi` (what a person types) and `saarthi-node` (the daemon)
          # come together, as a machine running sessions needs both.
          mkBin = pname: bins: craneLib.buildPackage (common // {
            inherit pname;
            cargoArtifacts = deps;
            cargoExtraArgs = "--locked " + lib.concatMapStringsSep " " (b: "--bin ${b}") bins;
            meta.mainProgram = builtins.head bins;
          });
          # What design/tools draws with, for the design and for the guide's look.
          designPython = pkgs.python3.withPackages (p: [ p.brotli p.fonttools p.numpy p.pillow p.shapely p.uharfbuzz ]);
          # What the programs and the app have in them of others, and the check that it is written down.
          thirdParty = import ./nix/notices.nix {
            inherit pkgs lib libtailscale cargoVendorDir;
            src = saarthiSrc;
            root = lib.fileset.toSource {
              root = ./.;
              fileset = lib.fileset.unions [
                (lib.fileset.fileFilter (f: lib.hasSuffix ".gradle.kts" f.name) ./android)
                ./design/web/OFL-Anek.txt
                ./design/web/OFL-Plex.txt
                ./THIRD-PARTY-NOTICES
              ];
            };
          };
        in lib.mkMerge [ {
          _module.args.pkgs = pkgs;

          # The deployable binaries, the defaults of the hub and node modules.
          packages = rec {
            inherit libtailscale libtailscale-android libghostty-vt-android libghostty-vt;
            saarthi-hub = mkBin "saarthi-hub" [ "saarthi-hub" ];
            saarthi = mkBin "saarthi" [ "saarthi" "saarthi-node" ];
            inherit (thirdParty) notices;
            # What a release attaches for this system: the three programs for a machine without Nix (ADR-0107).
            portable = import ./nix/portable.nix {
              inherit pkgs lib common deps libtailscale libghostty-vt;
              inherit (inputs) crane;
              inherit (thirdParty) notices;
            };
            # The user guide for GitHub Pages: mdBook, with the command-line reference and
            # the decision records added by docs/guide/build.py, and its look drawn by
            # docs/guide/drawn.py with the design's own tools.
            docs = pkgs.runCommand "saarthi-docs" {
              nativeBuildInputs = [
                saarthi
                saarthi-hub
                pkgs.mdbook
                designPython
              ];
              IBM_PLEX = pkgs.ibm-plex;
              PYTHONDONTWRITEBYTECODE = 1;
              src = lib.fileset.toSource {
                root = ./.;
                fileset = lib.fileset.unions [ ./docs ./notes ./design/tokens.css ./design/tokens.json ./design/tools ./design/web ];
              };
            } "python3 $src/docs/guide/build.py $src $out";
          };

          devShells.default = pkgs.mkShell {
            packages = [
              pkgs.python3
              pkgs.cargo
              pkgs.rustc
              pkgs.clippy
              pkgs.rustfmt
              pkgs.rust-analyzer
              pkgs.protobuf
              pkgs.jq
              pkgs.sqlite
              pkgs.openssl
              pkgs.pkg-config
              inputs.yajna.packages.${system}.yajna
            ];
            PROTOC = "${pkgs.protobuf}/bin/protoc";
            LIBTAILSCALE_LIB_DIR = "${libtailscale}/lib";
            # The shell holder's screen (ADR-0078), linked into the node.
            LIBGHOSTTY_VT = "${libghostty-vt}";
            RUST_SRC_PATH = "${pkgs.rustPlatform.rustLibSrc}";
            SAARTHI_TEST_PI = lib.getExe pi;
          };

          # How the design is drawn and checked (docs/design/README.md): `nix run .#design -- check`,
          # from the repository, whose design/tokens.json it reads and whose design/out it writes.
          # Its Python and its Chrome are nobody else's, so they stay out of the default shell.
          apps.design = {
            type = "app";
            meta.description = "Draws saarthi's design and checks it";
            program = lib.getExe (pkgs.writeShellApplication {
              name = "saarthi-design";
              runtimeInputs = [
                pkgs.git
                designPython
              ];
              text = ''
                root=$(git rev-parse --show-toplevel)
                export IBM_PLEX=${pkgs.ibm-plex}
                # On macOS and on Linux the program has a name of its own.
                for chrome in ${pkgs.playwright-driver.components.chromium-headless-shell}/*/{chrome-headless-shell,headless_shell}; do
                  if [ -x "$chrome" ]; then export DESIGN_CHROME="$chrome"; fi
                done
                export PYTHONDONTWRITEBYTECODE=1
                exec python3 "$root/design/tools" "$@"
              '';
            });
          };

          # The Android app and the client core for Android: the SDK with an arm64 emulator
          # image, the NDK, cargo-ndk, Gradle and a JDK. Several GB, so it is a shell of its
          # own and the default shell and the checks stay light.
          # The same with the Codex that its tests start (`crates/hub/tests/codex.rs`): 600 MB that nobody else needs.
          devShells.codex = config.devShells.default.overrideAttrs { SAARTHI_TEST_CODEX = "${codex}/bin/codex"; };

          devShells.android = pkgs.mkShell {
            packages = [
              rustAndroid
              pkgs.cargo-ndk
              pkgs.gradle
              pkgs.jdk17
              android.androidsdk
              # A local ntfy for push in development (ADR-0025).
              pkgs.ntfy-sh
            ];
            # The core links libtailscale for the phone; build-core.sh copies it into the
            # app's jniLibs. The host's archive is for the bindings generator's host build.
            LIBTAILSCALE_ANDROID_LIB_DIR = "${libtailscale-android}/lib";
            LIBTAILSCALE_LIB_DIR = "${libtailscale}/lib";
            # The terminal renderer's library (ADR-0054); build-core.sh links it into
            # libvtjni.so.
            LIBGHOSTTY_VT_ANDROID = "${libghostty-vt-android}";
            # The app's monospace face (ADR-0069), copied into its resources by build-core.sh.
            JETBRAINS_MONO = "${pkgs.jetbrains-mono}/share/fonts/truetype";
            # The terminal's face: the same, with the Nerd Font icons that yazi, starship
            # and the like draw, each within a cell.
            JETBRAINS_MONO_NERD = "${pkgs.nerd-fonts.jetbrains-mono}/share/fonts/truetype/NerdFonts/JetBrainsMono";
            # The design's faces (ADR-0102): Plex whole, as its reserved name asks, and Anek unpacked,
            # as Android reads no woff2.
            IBM_PLEX = "${pkgs.ibm-plex}/share/fonts/truetype";
            ANEK_DEVANAGARI = pkgs.runCommand "AnekDevanagari.ttf" { nativeBuildInputs = [ pkgs.woff2 ]; } ''
              cp ${./design/tools/fonts/AnekDevanagari.woff2} anek.woff2
              woff2_decompress anek.woff2
              cp anek.ttf $out
            '';
            ANDROID_HOME = sdk;
            ANDROID_SDK_ROOT = sdk;
            ANDROID_NDK_HOME = "${sdk}/ndk/${android.ndk-bundle.version}";
            JAVA_HOME = pkgs.jdk17.home;
            # Emulator devices and Android tool state live outside the repo and the store.
            shellHook = ''
              export ANDROID_USER_HOME="''${XDG_STATE_HOME:-$HOME/.local/state}/saarthi/android"
              export ANDROID_AVD_HOME="$ANDROID_USER_HOME/avd"
              export GRADLE_USER_HOME="''${XDG_STATE_HOME:-$HOME/.local/state}/saarthi/gradle"
              mkdir -p "$ANDROID_AVD_HOME"
            '';
          };

          # The notebook passes yajna validate; the spikes are there because runs name their
          # scripts in them, and validate checks that a run's script exists.
          checks.notebook = pkgs.runCommand "saarthi-notebook" {
            nativeBuildInputs = [ inputs.yajna.packages.${system}.yajna ];
          } ''
            cd ${lib.fileset.toSource {
              root = ./.;
              fileset = lib.fileset.unions [ ./yajna.toml ./notes ./spikes ];
            }}
            yajna --root . validate
            touch $out
          '';

          # The modules evaluate to the services and flags they promise.
          checks.modules = import ./nix/module-tests.nix {
            inherit pkgs lib;
            inherit (inputs) nixpkgs self;
          };

          # The version is written in Cargo.toml alone: the lock file has it for every crate
          # of ours, and the app's build takes its own from there.
          checks.version = let
            old = lib.filter (p: !(p ? source) && p.version != version) (lib.importTOML ./Cargo.lock).package;
            gradle = builtins.readFile ./android/app/build.gradle.kts;
          in
            assert lib.assertMsg (old == [ ])
              "Cargo.lock does not have ${version} for ${lib.concatMapStringsSep ", " (p: p.name) old}: use cargo xtask bump";
            assert lib.assertMsg (!lib.hasInfix "versionName = \"" gradle && lib.hasInfix "resolve(\"Cargo.toml\")" gradle)
              "android/app/build.gradle.kts writes a version of its own";
            pkgs.runCommand "saarthi-version" { } "touch $out";

          # The tables docs/architecture.md lists are those the hub's migrations make.
          checks.tables = pkgs.runCommand "saarthi-tables" { nativeBuildInputs = [ pkgs.sqlite ]; } ''
            cat ${./crates/hub/migrations}/*.sql | sqlite3 hub.db
            sqlite3 hub.db "SELECT name FROM pragma_table_list
              WHERE schema = 'main' AND type <> 'shadow' AND name NOT LIKE 'sqlite_%'" | sort > made
            sed -n '/^## 7/,/^## 8/s/^| `\([a-z_]*\)` |.*/\1/p' ${./docs/architecture.md} | sort > listed
            diff made listed
            touch $out
          '';

          # The guide says of which day the prices are that costs are worked out from.
          checks.prices = pkgs.runCommand "saarthi-prices" { } ''
            read=$(sed -n 's/^pub const READ: &str = "\(.*\)";/\1/p' ${./crates/proto/src/prices.rs})
            test -n "$read"
            for page in ${./docs/guide/src/setup/hub.md} ${./docs/guide/src/using/sessions.md}; do
              grep -q "at list prices of $read" "$page"
            done
            touch $out
          '';

          # What the last release's protos said still holds, but for what is broken on purpose.
          checks.protos = import ./nix/protos.nix { inherit pkgs; protos = ./crates/proto/proto; };

          # THIRD-PARTY-NOTICES is what is built with now, and nothing in it is under a licence that is not allowed.
          checks.notices = thirdParty.check;

          # The guide builds and every relative link in it resolves.
          checks.docs = config.packages.docs;

          # The layout is rustfmt's, as rustfmt.toml sets it. rustfmt does not follow `include!`, so
          # the generated proto code stays as prost writes it.
          checks.fmt = craneLib.cargoFmt {
            inherit (common) pname version;
            src = lib.fileset.toSource {
              root = ./.;
              fileset = lib.fileset.unions [ ./Cargo.toml ./rustfmt.toml ./crates ];
            };
          };

          # No warning of rustc's or clippy's, in the tests and examples too.
          checks.clippy = craneLib.cargoClippy (common // noArtifacts // {
            CARGO_PROFILE = "dev";
            cargoArtifacts = devDeps;
            cargoClippyExtraArgs = "--workspace --all-targets -- -D warnings";
          });

          # The cargo workspace's tests, in the dev profile on dependencies of their own
          # (crane): after a change 211 s instead of 404 in release, every test passing
          # (EXP-20261222-hanze7); spikes/ and docs/ stay out of the source.
          checks.workspace = craneLib.cargoTest (common // noArtifacts // {
            # The shared arguments keep the packages free of tests; this one runs them.
            doCheck = true;
            CARGO_PROFILE = "dev";
            cargoArtifacts = devDeps;
            cargoTestExtraArgs = "--workspace --no-fail-fast";
            SAARTHI_TEST_PI = lib.getExe pi;
            # protoc for the test that the committed proto code is current, curl for the
            # stand-in claude that posts hooks (example_app.rs). On macOS a session's
            # background shells are seen to end by lsof, which the sandbox's PATH lacks. git, as a
            # fork says how its directory stands. jq, as the guide's examples for scripts are run.
            nativeBuildInputs = common.nativeBuildInputs ++ [ pkgs.protobuf pkgs.curl pkgs.git pkgs.jq pkgs.python3 ]
              ++ lib.optionals pkgs.stdenv.hostPlatform.isDarwin [ pkgs.lsof ];
            # On Linux the tests' files are kept in memory: the hub commits event by event, and
            # with a disk's fsync for each the tests of a backlog measure the disk. A command
            # run through the hub starts in its user's home (exec.rs); the sandbox's HOME
            # (/homeless-shelter) does not exist.
            preCheck = lib.optionalString pkgs.stdenv.hostPlatform.isLinux ''
              export TMPDIR="$(mktemp -d -p /dev/shm)"
            '' + ''export HOME="$(mktemp -d)"'';
          });

          # The node as an app embeds it, with none of its features (ADR-0094): it builds and
          # passes its tests with neither libghostty-vt nor libtailscale to be found.
          checks.embedded = let
            light = removeAttrs common [ "LIBTAILSCALE_LIB_DIR" "LIBGHOSTTY_VT" "buildInputs" ] // {
              pname = "saarthi-embedded";
              doCheck = true;
              CARGO_PROFILE = "dev";
              cargoExtraArgs = "--locked -p saarthi-node --no-default-features";
            };
          in craneLib.cargoTest (light // noArtifacts // {
            cargoArtifacts = craneLib.buildDepsOnly light;
            nativeBuildInputs = common.nativeBuildInputs ++ [ pkgs.git ]
              ++ lib.optionals pkgs.stdenv.hostPlatform.isDarwin [ pkgs.lsof ];
            preCheck = ''export HOME="$(mktemp -d)"'';
          });
        }
        # The sandboxes on Linux, which a build cannot make, on a machine of their own (ADR-0105); the
        # aarch64 builders run none.
        (lib.mkIf (system == "x86_64-linux") {
          checks.boxes = import ./nix/boxes.nix {
            inherit pkgs lib craneLib common pi codex;
            cargoArtifacts = devDeps;
          };
        }) ];
    };
}
