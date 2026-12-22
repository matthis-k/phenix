{
  description = "Phenix Canvas — standalone Rust canvas, Android APK and developer shell";

  inputs = {
    phenix-pins = {
      url = "github:matthis-k/phenix-pins";
      inputs.phenix-flake-ci.follows = "phenix-flake-ci";
    };
    flake-parts.follows = "phenix-pins/flake-parts";
    phenix-flake-ci.url = "github:matthis-k/phenix-flake-ci";
    nixpkgs.follows = "phenix-pins/nixpkgs";
    rust-overlay.follows = "phenix-pins/rust-overlay";
    phenix-qt-lib = {
      url = "github:matthis-k/phenix-qt-lib/a6d25e2be536313a4132fe880070e1e9c7a7fa74";
      inputs = {
        flake-parts.follows = "flake-parts";
        nixpkgs.follows = "nixpkgs";
        phenix-flake-ci.follows = "phenix-flake-ci";
        phenix-pins.follows = "phenix-pins";
      };
    };
  };

  outputs =
    {
      self,
      nixpkgs,
      rust-overlay,
      phenix-qt-lib,
      phenix-flake-ci,
      phenix-pins,
      ...
    }:
    let
      system = "x86_64-linux";
      pkgs = import nixpkgs {
        inherit system;
        overlays = [ rust-overlay.overlays.default ];
        config = {
          allowUnfree = true;
          android_sdk.accept_license = true;
        };
      };
      rust = pkgs.rust-bin.stable."1.89.0".default.override {
        extensions = [
          "rust-src"
          "rustfmt"
          "clippy"
        ];
        targets = [
          "aarch64-linux-android"
          "x86_64-linux-android"
        ];
      };
      tools = [
        rust
        pkgs.jdk17
        pkgs.zip
        pkgs.unzip
        pkgs.android-tools
      ];
      # Qt 6.10 Android kits use NDK r27c and SDK build tools 36.
      # Keep the host/target kit and SDK pins consistent with CI.
      qtNdkVersion = "27.2.12479018";
      qtCompileSdk = "36";
      qtBuildTools = "36.0.0";
      qtAndroid = pkgs.androidenv.composeAndroidPackages {
        platformVersions = [ qtCompileSdk ];
        buildToolsVersions = [ qtBuildTools ];
        includeNDK = true;
        ndkVersions = [ qtNdkVersion ];
        includeEmulator = false;
        includeSystemImages = false;
      };
      qtSdk = "${qtAndroid.androidsdk}/libexec/android-sdk";
      # External Qt host kits run host tools (qmlimportscanner, qsb) against
      # standard Linux libraries. Provide them explicitly on NixOS too.
      qtHostRuntimeLibs = [
        pkgs.krb5
        pkgs.glib
        pkgs.zlib
        pkgs.zstd
        pkgs.brotli
        pkgs.libxkbcommon
        pkgs.libx11
        pkgs.libxcb
        pkgs.libglvnd
        pkgs.fontconfig
        pkgs.freetype
        pkgs.dbus
        pkgs.stdenv.cc.cc.lib
      ];
      qtHostRuntimeLibPath = pkgs.lib.makeLibraryPath qtHostRuntimeLibs;
      qtAndroidEnv = {
        ANDROID_HOME = qtSdk;
        ANDROID_SDK_ROOT = qtSdk;
        ANDROID_NDK_HOME = "${qtSdk}/ndk/${qtNdkVersion}";
        ANDROID_BUILD_TOOLS_VERSION = qtBuildTools;
        ANDROID_COMPILE_SDK = qtCompileSdk;
        ANDROID_MIN_SDK = "26";
        JAVA_HOME = "${pkgs.jdk17}";
      };
      # Phenix.Ui is shared source, not a copied component or a desktop runtime
      # dependency. The pinned input supplies the QML API for desktop and Android.
      phenixUiQmlDir = "${phenix-qt-lib}/Phenix/Ui";
      checkConfig = import ./ci/flake-check-config.nix;
      # Credential-free shared Flake CI callers until Tailscale builder
      # secrets and tailnet grants are configured for this repository.
      flakeCiWorkflows = {
        trusted = phenix-flake-ci.lib.mkFlakeCiWorkflow {
          ci = {
            backend = "nix-dag";
          };
          configPath = "ci/flake-check-config.nix";
          libraryRef = phenix-flake-ci.rev;
          name = "Phenix Canvas CI (trusted Nix)";
          events = {
            pullRequest = false;
            pushBranches = [ "main" ];
            workflowDispatch = true;
          };
        };
        pullRequest = phenix-flake-ci.lib.mkFlakeCiWorkflow {
          ci = {
            backend = "nix-dag";
          };
          configPath = "ci/flake-check-config.nix";
          libraryRef = phenix-flake-ci.rev;
          name = "Phenix Canvas CI (pull request)";
          events = {
            pullRequest = true;
            pushBranches = [ ];
            workflowDispatch = false;
          };
        };
      };
      src = pkgs.lib.cleanSource ./.;
      cargoDeps = pkgs.rustPlatform.importCargoLock {
        lockFile = ./Cargo.lock;
        allowBuiltinFetchGit = true;
      };
      makeQtApp =
        verification:
        pkgs.stdenv.mkDerivation {
          pname = if verification then "phenix-canvas-qt-verification" else "phenix-canvas-qt";
          version = "0.1.0";
          inherit src cargoDeps;
          nativeBuildInputs = [
            rust
            pkgs.cmake
            pkgs.ninja
            pkgs.pkg-config
            pkgs.rustPlatform.cargoSetupHook
            pkgs.qt6.wrapQtAppsHook
            pkgs.qt6.qtshadertools
          ];
          buildInputs = [
            pkgs.qt6.qtbase
            pkgs.qt6.qtdeclarative
            pkgs.qt6.qtsvg
            pkgs.qt6.qtimageformats
            pkgs.qt6.qtmultimedia
            pkgs.qt6.qtwebchannel
            pkgs.qt6.qtpositioning
            pkgs.qt6.qtwebengine
            pkgs.qt6.qtshadertools
          ];
          cmakeDir = "../apps/qt";
          cmakeFlags = [
            (if verification then "-DCANVAS_BUILD_VERIFICATION=ON" else "-DCANVAS_BUILD_VERIFICATION=OFF")
            "-DCANVAS_BUILD_REVISION=${self.rev or self.dirtyRev or "local"}"
            "-DPHENIX_UI_QML_DIR=${phenixUiQmlDir}"
          ];
          CARGO_NET_OFFLINE = "true";
          # Keep rusqlite's declared bundled SQLite instead of cargoUseSystemLibs.
          LIBSQLITE3_SYS_USE_PKG_CONFIG = "0";
          preBuild = ''
            export LIBSQLITE3_SYS_USE_PKG_CONFIG=0
          '';
          # Exercise the installed wrapper in a separate flake check. Do not
          # prevent installation of a diagnostic build when a scenario fails.
          doCheck = false;
          meta.mainProgram = "phenix-canvas";
        };
      qtApp = makeQtApp false;
      qtVerification = makeQtApp true;
      qtChecks =
        pkgs.runCommand "phenix-canvas-qt-checks"
          {
            nativeBuildInputs = [
              pkgs.bash
              pkgs.coreutils
            ];
          }
          ''
            export FONTCONFIG_FILE="${pkgs.makeFontsConf { fontDirectories = [ pkgs.dejavu_fonts ]; }}"
            bash ${./nix/test-qt.sh} "${qtVerification}/bin/phenix-canvas" "$out" ${./apps/qt/executable-checks.tsv}
          '';
      # Build the shared Qt application for Android with an installed Qt
      # host/Android kit pair; no separate legacy Android implementation.
      apkBuilder = pkgs.writeShellApplication {
        name = "phenix-canvas-apk";
        runtimeInputs = [
          pkgs.bash
          pkgs.nix
          pkgs.coreutils
        ];
        text = ''
          abi="$1"
          if [[ -z "$abi" ]] || [[ "$abi" != "arm64-v8a" && "$abi" != "x86_64" ]]; then
            echo "usage: phenix-canvas-apk <arm64-v8a|x86_64>" >&2
            exit 2
          fi
          export PHENIX_QT_ANDROID_BUILD_DIR="$PWD/build/qt-android-$abi"
          export PHENIX_QT_ANDROID_DIST_DIR="$PWD/dist"
          export PHENIX_GRADLE_HOME="$PWD/build/gradle-qt"
          export PHENIX_CANVAS_REVISION="${self.rev or self.dirtyRev or "local"}"
          exec nix develop --accept-flake-config "${self}#qt-android" --command \
            bash "${src}/nix/build-qt-android.sh" "$abi"
        '';
      };
      signLocal = pkgs.writeShellApplication {
        name = "phenix-canvas-sign";
        runtimeInputs = [
          pkgs.jdk17
          pkgs.coreutils
          pkgs.android-tools
        ];
        text = ''
          export JAVA_HOME="${pkgs.jdk17}"
          export APKSIGNER="${qtSdk}/build-tools/${qtBuildTools}/apksigner"
        ''
        + builtins.readFile ./nix/sign-local.sh;
      };
      # A single pinned toolchain and vendored dependency closure for local
      # and CI checks. Test output is available in the derivation build log.
      # Renderer mechanisms can be checked without Qt, Android or Cargo dependencies.
      renderChecks =
        pkgs.runCommand "phenix-canvas-render-checks"
          {
            nativeBuildInputs = [ rust ];
          }
          ''
            mkdir -p "$out"
            rustc --edition=2021 --test ${./crates/canvas-render/src}/lib.rs -o renderer-tests
            set -o pipefail
            ./renderer-tests | tee "$out/results.txt"
          '';
      tests = pkgs.stdenv.mkDerivation {
        pname = "phenix-canvas-tests";
        version = "0.1.0";
        inherit src cargoDeps;
        nativeBuildInputs = [
          rust
          pkgs.rustPlatform.cargoSetupHook
        ];
        LIBSQLITE3_SYS_USE_PKG_CONFIG = "0";
        dontConfigure = true;
        buildPhase = ''
          runHook preBuild
          cargo test --workspace --locked --offline
          c++ -std=c++17 -O2 -Wall -Wextra -Werror -pthread -Iapps/qt apps/qt/tests/ordered_workers_test.cpp -o "$TMPDIR/ordered-workers-test"
          timeout 30 "$TMPDIR/ordered-workers-test"
          # Tile lattice, LRU, damage and native resource lifetime now
          # run in the renderer and canvas-app Rust workspace tests.
          runHook postBuild
        '';
        installPhase = "touch $out";
      };
      scenarios = pkgs.stdenv.mkDerivation {
        pname = "phenix-canvas-scenarios";
        version = "0.1.0";
        inherit src cargoDeps;
        nativeBuildInputs = [
          rust
          pkgs.rustPlatform.cargoSetupHook
          pkgs.python3
        ];
        LIBSQLITE3_SYS_USE_PKG_CONFIG = "0";
        dontConfigure = true;
        buildPhase = ''
          runHook preBuild
          mkdir -p scenario-results
          cargo run --locked --offline -p canvas-standard --bin scenario-matrix > scenario-results/matrix.tsv
          python3 nix/summarize-scenarios.py scenario-results/matrix.tsv | tee scenario-results/matrix.md
          runHook postBuild
        '';
        installPhase = ''
          mkdir -p "$out"
          cp scenario-results/* "$out/"
        '';
      };
    in
    {
      packages.${system} = {
        apk = apkBuilder;
        qt = qtApp;
        qt-verification = qtVerification;
        default = qtApp;
      };
      apps.${system} = {
        pin-policy = {
          type = "app";
          program = "${
            phenix-flake-ci.lib.mkPinPolicyApp {
              inherit pkgs;
              owner = "matthis-k";
              repoPattern = "^phenix";
              checks = [
                "branch"
                "shared"
              ];
              mode = "enforce";
              sharedInput = "phenix-pins";
              independentInputs = phenix-pins.lib.independentNixpkgs;
            }
          }/bin/pin-policy";
        };
        default = {
          type = "app";
          program = "${qtApp}/bin/phenix-canvas";
        };
        qt = {
          type = "app";
          program = "${qtApp}/bin/phenix-canvas";
        };
        apk = {
          type = "app";
          program = "${apkBuilder}/bin/phenix-canvas-apk";
        };
        qt-android = {
          type = "app";
          program = "${apkBuilder}/bin/phenix-canvas-apk";
        };
        sign = {
          type = "app";
          program = "${signLocal}/bin/phenix-canvas-sign";
        };
      };
      checks.${system} = {
        inherit tests scenarios;
        qt = qtChecks;
        render = renderChecks;
        workflow-trusted = pkgs.runCommand "phenix-canvas-workflow-trusted" { } ''
          diff -u ${pkgs.writeText "flake-ci-trusted.yml" flakeCiWorkflows.trusted} ${./.github/workflows/flake-ci-trusted.yml}
          touch $out
        '';
        workflow-pr = pkgs.runCommand "phenix-canvas-workflow-pr" { } ''
          diff -u ${pkgs.writeText "flake-ci-pr.yml" flakeCiWorkflows.pullRequest} ${./.github/workflows/flake-ci-pr.yml}
          touch $out
        '';
      };
      lib.flakeCiWorkflows = flakeCiWorkflows;
      devShells.${system} = {
        default = pkgs.mkShell (
          qtAndroidEnv
          // {
            packages = tools ++ [
              pkgs.cmake
              pkgs.ninja
              pkgs.pkg-config
              pkgs.git
              pkgs.python3
            ];
          }
        );
        # No host compiler is injected: qt-cmake selects the NDK compiler.
        # The official Qt host/target kits are provided as explicit inputs.
        qt-android = pkgs.mkShellNoCC (
          qtAndroidEnv
          // {
            packages = tools ++ [
              pkgs.cmake
              pkgs.ninja
              pkgs.pkg-config
              pkgs.git
              pkgs.python3
            ];
            PHENIX_CARGO_VENDOR = cargoDeps;
            PHENIX_UI_QML_DIR = phenixUiQmlDir;
            CARGO_NET_OFFLINE = "true";
            LIBSQLITE3_SYS_USE_PKG_CONFIG = "0";
            shellHook = ''
              if [ -e /etc/NIXOS ]; then
                export LD_LIBRARY_PATH="${qtHostRuntimeLibPath}''${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
              fi
            '';
          }
        );
        qt = pkgs.mkShell {
          inputsFrom = [ qtApp ];
          PHENIX_UI_QML_DIR = phenixUiQmlDir;
          LIBSQLITE3_SYS_USE_PKG_CONFIG = "0";
          packages = [
            rust
            pkgs.cmake
            pkgs.ninja
            pkgs.pkg-config
            pkgs.python3
          ];
          FONTCONFIG_FILE = "${pkgs.makeFontsConf { fontDirectories = [ pkgs.dejavu_fonts ]; }}";
        };
      };
    };
}
