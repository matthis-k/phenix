{
  description = "Phenix Canvas — standalone Rust canvas, Android APK and developer shell";

  inputs = {
    flake-parts = {
      url = "github:hercules-ci/flake-parts";
      inputs.nixpkgs-lib.follows = "nixpkgs";
    };
    phenix-pins = {
      url = "github:matthis-k/phenix-pins";
      inputs.flake-parts.follows = "flake-parts";
      inputs.phenix-flake-ci.follows = "phenix-flake-ci";
    };
    phenix-flake-ci.url = "github:matthis-k/phenix-flake-ci";
    nixpkgs.follows = "phenix-pins/nixpkgs";
    rust-overlay.follows = "phenix-pins/rust-overlay";
    phenix-qt-lib = {
      url = "github:matthis-k/phenix-qt-lib/c788d5ceb5fdfee61d8b71258b3a3ae3f5efaffe";
      inputs = {
        flake-parts.follows = "flake-parts";
        nixpkgs.follows = "nixpkgs";
        phenix-flake-ci.follows = "phenix-flake-ci";
        phenix-pins.follows = "phenix-pins";
      };
    };
  };

  outputs = { self, nixpkgs, rust-overlay, phenix-qt-lib, phenix-flake-ci, ... }:
    let
      system = "x86_64-linux";
      pkgs = import nixpkgs {
        inherit system;
        overlays = [ rust-overlay.overlays.default ];
        config = { allowUnfree = true; android_sdk.accept_license = true; };
      };
      rust = pkgs.rust-bin.stable."1.89.0".default.override {
        extensions = [ "rust-src" "rustfmt" "clippy" ];
        targets = [ "aarch64-linux-android" "x86_64-linux-android" ];
      };
      compileSdk = "35";
      buildTools = "35.0.0";
      ndkVersion = "28.2.13676358";
      android = pkgs.androidenv.composeAndroidPackages {
        platformVersions = [ compileSdk ];
        buildToolsVersions = [ buildTools ];
        includeNDK = true;
        ndkVersions = [ ndkVersion ];
        includeEmulator = false;
        includeSystemImages = false;
      };
      sdk = "${android.androidsdk}/libexec/android-sdk";
      ndk = "${sdk}/ndk/${ndkVersion}";
      tools = [ rust pkgs.jdk17 pkgs.zip pkgs.unzip pkgs.android-tools ];
      env = {
        ANDROID_HOME = sdk;
        ANDROID_SDK_ROOT = sdk;
        ANDROID_NDK_HOME = ndk;
        ANDROID_BUILD_TOOLS_VERSION = buildTools;
        ANDROID_COMPILE_SDK = compileSdk;
        ANDROID_MIN_SDK = "26";
        JAVA_HOME = "${pkgs.jdk17}";
      };
      # Qt 6.8's official Android kit uses NDK r27c. Keep this explicit
      # until the older non-Qt APK is removed; do not silently substitute
      # a different NDK for prebuilt Qt libraries.
      qtNdkVersion = "27.2.12479018";
      qtAndroid = pkgs.androidenv.composeAndroidPackages {
        platformVersions = [ compileSdk ];
        buildToolsVersions = [ buildTools ];
        includeNDK = true;
        ndkVersions = [ qtNdkVersion ];
        includeEmulator = false;
        includeSystemImages = false;
      };
      qtSdk = "${qtAndroid.androidsdk}/libexec/android-sdk";
      qtAndroidEnv = env // {
        ANDROID_HOME = qtSdk;
        ANDROID_SDK_ROOT = qtSdk;
        ANDROID_NDK_HOME = "${qtSdk}/ndk/${qtNdkVersion}";
      };
      # Phenix.Ui is shared source, not a copied component or a desktop runtime
      # dependency. The pinned input supplies the QML API for desktop and Android.
      phenixUiQmlDir = "${phenix-qt-lib}/Phenix/Ui";
      checkConfig = import ./ci/flake-check-config.nix;
      flakeCiWorkflows = phenix-flake-ci.lib.mkFlakeCiWorkflows {
        ci = checkConfig.ci;
        configPath = "ci/flake-check-config.nix";
        libraryRef = phenix-flake-ci.rev;
        name = "Phenix Canvas CI";
      };
      src = pkgs.lib.cleanSource ./.;
      cargoDeps = pkgs.rustPlatform.importCargoLock { lockFile = ./Cargo.lock; allowBuiltinFetchGit = true; };
      apkUnsigned = pkgs.stdenv.mkDerivation (env // {
        pname = "phenix-canvas-android-unsigned";
        version = "0.1.0";
        inherit src cargoDeps;
        nativeBuildInputs = tools ++ [ pkgs.rustPlatform.cargoSetupHook ];
        dontConfigure = true;
        dontFixup = true;
        buildPhase = ''
          runHook preBuild
          bash nix/build-apk.sh "$PWD/apk-output"
          runHook postBuild
        '';
        installPhase = ''
          mkdir -p "$out"
          cp apk-output/phenix-canvas-unsigned.apk "$out/"
        '';
      });
      qtApp = pkgs.stdenv.mkDerivation {
        pname = "phenix-canvas-qt";
        version = "0.1.0";
        inherit src cargoDeps;
        nativeBuildInputs = [ rust pkgs.cmake pkgs.ninja pkgs.pkg-config
          pkgs.rustPlatform.cargoSetupHook pkgs.qt6.wrapQtAppsHook pkgs.qt6.qtshadertools ];
        buildInputs = [ pkgs.qt6.qtbase pkgs.qt6.qtdeclarative pkgs.qt6.qtsvg pkgs.qt6.qtwebengine pkgs.qt6.qtshadertools ];
        cmakeDir = "../apps/qt";
        cmakeFlags = [ "-DCANVAS_BUILD_REVISION=${self.rev or self.dirtyRev or "local"}" "-DPHENIX_UI_QML_DIR=${phenixUiQmlDir}" ];
        CARGO_NET_OFFLINE = "true";
        # Exercise the installed wrapper in a separate flake check. Do not
        # prevent installation of a diagnostic build when a scenario fails.
        doCheck = false;
        meta.mainProgram = "phenix-canvas";
      };
      qtChecks = pkgs.runCommand "phenix-canvas-qt-checks" {
        nativeBuildInputs = [ pkgs.bash pkgs.coreutils ];
      } ''
        export FONTCONFIG_FILE="${pkgs.makeFontsConf { fontDirectories = [ pkgs.dejavu_fonts ]; }}"
        bash ${./nix/test-qt.sh} "${qtApp}/bin/phenix-canvas" "$out"
      '';
      # Production signing must happen outside the Nix store with a private key.
      apk = pkgs.runCommand "phenix-canvas-android-debug-0.1.0" {
        nativeBuildInputs = [ pkgs.jdk17 ];
        JAVA_HOME = "${pkgs.jdk17}";
      } ''
        export HOME="$TMPDIR"
        mkdir -p "$out"
        keytool -genkeypair -keystore "$TMPDIR/debug.jks" -storepass android \
          -keypass android -alias androiddebugkey -keyalg RSA -keysize 2048 \
          -validity 3650 -dname "CN=Phenix Canvas Development" -noprompt
        ${sdk}/build-tools/${buildTools}/apksigner sign \
          --ks "$TMPDIR/debug.jks" --ks-key-alias androiddebugkey \
          --ks-pass pass:android --key-pass pass:android \
          --out "$out/phenix-canvas.apk" ${apkUnsigned}/phenix-canvas-unsigned.apk
        ${sdk}/build-tools/${buildTools}/apksigner verify --verbose "$out/phenix-canvas.apk"
      '';
      signLocal = pkgs.writeShellApplication {
        name = "phenix-canvas-sign";
        runtimeInputs = [ pkgs.jdk17 pkgs.coreutils pkgs.android-tools ];
        text = ''
          export JAVA_HOME="${pkgs.jdk17}"
          export APKSIGNER="${sdk}/build-tools/${buildTools}/apksigner"
          export UNSIGNED_APK="${apkUnsigned}/phenix-canvas-unsigned.apk"
        '' + builtins.readFile ./nix/sign-local.sh;
      };
      # A single pinned toolchain and vendored dependency closure for local
      # and CI checks. Test output is available in the derivation build log.
      # Renderer mechanisms can be checked without Qt, Android or Cargo dependencies.
      renderChecks = pkgs.runCommand "phenix-canvas-render-checks" {
        nativeBuildInputs = [ rust ];
      } ''
        mkdir -p "$out"
        rustc --edition=2021 --test ${./crates/canvas-render/src}/lib.rs -o renderer-tests
        set -o pipefail
        ./renderer-tests | tee "$out/results.txt"
      '';
      tests = pkgs.stdenv.mkDerivation {
        pname = "phenix-canvas-tests";
        version = "0.1.0";
        inherit src cargoDeps;
        nativeBuildInputs = [ rust pkgs.rustPlatform.cargoSetupHook pkgs.jdk17 ];
        dontConfigure = true;
        buildPhase = ''
          runHook preBuild
          cargo test --workspace --locked --offline
          c++ -std=c++17 -O2 -Wall -Wextra -Werror -pthread -Iapps/qt apps/qt/tests/ordered_workers_test.cpp -o "$TMPDIR/ordered-workers-test"
          timeout 30 "$TMPDIR/ordered-workers-test"
          # Tile lattice, LRU, damage and native resource lifetime now
          # run in the renderer and canvas-app Rust workspace tests.
          mkdir -p "$TMPDIR/input-tests"
          javac -d "$TMPDIR/input-tests" apps/android/java/dev/phenix/canvas/InputBindings.java apps/android/tests/InputBindingsTest.java
          java -cp "$TMPDIR/input-tests" dev.phenix.canvas.InputBindingsTest
          runHook postBuild
        '';
        installPhase = "touch $out";
      };
      scenarios = pkgs.stdenv.mkDerivation {
        pname = "phenix-canvas-scenarios";
        version = "0.1.0";
        inherit src cargoDeps;
        nativeBuildInputs = [ rust pkgs.rustPlatform.cargoSetupHook pkgs.python3 ];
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
    in {
      packages.${system} = { inherit apk; apk-unsigned = apkUnsigned; qt = qtApp; default = apk; };
      apps.${system}.sign = {
        type = "app";
        program = "${signLocal}/bin/phenix-canvas-sign";
      };
      checks.${system} = {
        inherit tests scenarios apk;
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
        default = pkgs.mkShell (env // {
          packages = tools;
        });
        # No host compiler is injected: qt-cmake selects the NDK compiler.
        # The official Qt host/target kits are provided as explicit inputs.
        qt-android = pkgs.mkShellNoCC (qtAndroidEnv // {
          packages = tools ++ [ pkgs.cmake pkgs.ninja pkgs.pkg-config pkgs.git ];
          PHENIX_CARGO_VENDOR = cargoDeps;
          PHENIX_UI_QML_DIR = phenixUiQmlDir;
          CARGO_NET_OFFLINE = "true";
        });
        qt = pkgs.mkShell {
          inputsFrom = [ qtApp ];
          PHENIX_UI_QML_DIR = phenixUiQmlDir;
          packages = [ rust pkgs.cmake pkgs.ninja pkgs.pkg-config pkgs.python3 ];
          FONTCONFIG_FILE = "${pkgs.makeFontsConf { fontDirectories = [ pkgs.dejavu_fonts ]; }}";
        };
      };
    };
}
