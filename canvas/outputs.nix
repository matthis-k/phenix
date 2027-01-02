{
  self,
  nixpkgs,
  pluginList,
  rust-overlay,
  phenix,
  phenix-qt-lib,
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
  src = pkgs.lib.cleanSource ./.;
  cargoDeps = pkgs.rustPlatform.importCargoLock {
    lockFile = ./Cargo.lock;
    allowBuiltinFetchGit = true;
  };
  pluginSource = import ./nix/plugin-source.nix {
    inherit (pkgs) lib;
    inherit
      pkgs
      rust
      pluginList
      src
      cargoDeps
      ;
  };
  canvasPlugins = pluginSource.own;
  # The release allowlist is independent of the full development composition.
  shippedPlugins = map (id: canvasPlugins.${id}) (pkgs.lib.importJSON ./plugins/release.json);
  developmentPlugins = map (id: canvasPlugins.${id}) (pkgs.lib.importJSON ./plugins/list.json);
  # Only the listed plugins are built. An empty list is a canvas without tools.
  mkPhenixCanvas = pkgs.lib.makeOverridable (
    {
      plugins,
      # Developer commands, which test the plugins of this repository.
      verification ? false,
    }:
    pkgs.stdenv.mkDerivation {
      pname = if verification then "phenix-canvas-qt-verification" else "phenix-canvas-qt";
      version = "0.1.0";
      src = pluginSource.sourceFor plugins;
      inherit cargoDeps;
      # The build compares these two. The source's own lists only the chosen
      # plugins, at the same versions.
      postPatch = ''
        cp Cargo.lock "$cargoDepsCopy/Cargo.lock"
      '';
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
        "-DCANVAS_BUILD_REVISION=${self.rev}"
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
    }
  );
  qtApp = mkPhenixCanvas { plugins = shippedPlugins; };
  qtVerification = mkPhenixCanvas {
    plugins = developmentPlugins ++ [ canvasPlugins.control ];
    verification = true;
  };
  # The control plugin provides scenario commands without the full developer
  # runner, which assumes all tool families (including media) are present.
  scenarioPlugins = shippedPlugins ++ [ canvasPlugins.control ];
  # To try on a tablet before it is accepted into the release composition.
  reviewPlugins = shippedPlugins ++ [ canvasPlugins.two-tone ];
  releaseVerification = mkPhenixCanvas { plugins = scenarioPlugins; };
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
  # The server is a development tool with its own lockfile. It never ships.
  canvasMcp =
    (pkgs.makeRustPlatform {
      cargo = rust;
      rustc = rust;
    }).buildRustPackage
      {
        pname = "canvas-mcp";
        version = "0.1.0";
        src = ./tools/canvas-mcp;
        cargoLock.lockFile = ./tools/canvas-mcp/Cargo.lock;
        meta.mainProgram = "canvas-mcp";
      };
  canvasMcpWithApp = pkgs.writeShellApplication {
    name = "canvas-mcp";
    text = ''
      exec ${canvasMcp}/bin/canvas-mcp --app "${qtVerification}/bin/phenix-canvas" "$@"
    '';
  };
  # Scenario files, and one MCP session, against the packaged application.
  controlChecks =
    pkgs.runCommand "phenix-canvas-control-checks"
      {
        nativeBuildInputs = [ pkgs.python3 ];
      }
      ''
        export FONTCONFIG_FILE="${pkgs.makeFontsConf { fontDirectories = [ pkgs.dejavu_fonts ]; }}"
        bash ${./nix/test-scenarios.sh} "${qtVerification}/bin/phenix-canvas" ${./scenarios} "$out"
        # A page pattern that only the development composition has.
        bash ${./nix/test-scenarios.sh} "${qtVerification}/bin/phenix-canvas" ${./plugins/two-tone/scenarios} "$out/two-tone"
        python3 ${./tools/canvas-mcp/tests/session.py} \
          "${canvasMcp}/bin/canvas-mcp" "${qtVerification}/bin/phenix-canvas"
      '';
  # Canvas without plugins, with an external plugin, and the shipping tools.
  plugins =
    let
      empty = mkPhenixCanvas { plugins = [ ]; };
      stamp = mkPhenixCanvas {
        plugins = [
          canvasPlugins.sidebar
          canvasPlugins.control
          {
            id = "triangle-stamp";
            requires = [ "sidebar" ];
            parts.canvas = ./apps/demo/examples/triangle-stamp;
          }
        ];
      };
      evaluates = plugins: (builtins.tryEval (mkPhenixCanvas { inherit plugins; }).drvPath).success;
    in
    # A missing requirement and a repeated plugin fail before anything builds.
    assert !evaluates [ canvasPlugins.diagram ];
    assert
      !evaluates [
        canvasPlugins.ink
        canvasPlugins.ink
      ];
    pkgs.runCommand "phenix-canvas-plugins" { } ''
      export FONTCONFIG_FILE="${pkgs.makeFontsConf { fontDirectories = [ pkgs.dejavu_fonts ]; }}"
      bash ${./nix/test-plugins.sh} ${src} ${empty}/bin/phenix-canvas ${stamp}/bin/phenix-canvas "$out"
      # Exercise the actual release composition, not just the full test build.
      bash ${./nix/test-scenarios.sh} ${releaseVerification}/bin/phenix-canvas ${./scenarios} "$out/release"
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
      abi="''${1:-}"
      mode="''${2:-}"
      if [[ "$abi" != "arm64-v8a" && "$abi" != "x86_64" ]] ||
         [[ -n "$mode" && "$mode" != "--scenarios" && "$mode" != "--review" ]] || (( $# > 2 )); then
        echo "usage: phenix-canvas-apk <arm64-v8a|x86_64> [--scenarios|--review]" >&2
        exit 2
      fi
      source=${pluginSource.sourceFor shippedPlugins}
      suffix=""
      if [[ "$mode" == "--scenarios" ]]; then
        source=${pluginSource.sourceFor scenarioPlugins}
        suffix="-scenarios"
        # This APK never substitutes for the shipping APK or its user data.
        export PHENIX_ANDROID_ISOLATED_REVIEW=ON
        export PHENIX_ANDROID_REVIEW_PACKAGE=dev.phenix.canvas.scenarios
        export PHENIX_ANDROID_REVIEW_LABEL="Phenix Canvas Scenarios"
      elif [[ "$mode" == "--review" ]]; then
        # Installs beside the user's app and cannot touch its notebooks.
        source=${pluginSource.sourceFor reviewPlugins}
        suffix="-review"
        export PHENIX_ANDROID_ISOLATED_REVIEW=ON
        export PHENIX_ANDROID_REVIEW_PACKAGE=dev.phenix.canvas.tabletreview
        export PHENIX_ANDROID_REVIEW_LABEL="Phenix Canvas Review"
      fi
      export PHENIX_QT_ANDROID_BUILD_DIR="$PWD/build/qt-android-$abi$suffix"
      export PHENIX_QT_ANDROID_DIST_DIR="$PWD/dist$suffix"
      export PHENIX_GRADLE_HOME="''${PHENIX_GRADLE_HOME:-$PWD/build/gradle-qt}"
      export PHENIX_CANVAS_REVISION="''${PHENIX_CANVAS_REVISION:-${self.rev}}"
      exec nix develop --accept-flake-config "${phenix}#canvas-qt-android" --command \
        bash "$source/nix/build-qt-android.sh" "$abi"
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
    phenix-canvas = qtApp;
    canvas-verification = qtVerification;
    canvas-apk = apkBuilder;
    canvas-mcp = canvasMcpWithApp;
  };
  apps.${system} = {
    phenix-canvas = {
      type = "app";
      program = "${qtApp}/bin/phenix-canvas";
    };
    canvas-apk = {
      type = "app";
      program = "${apkBuilder}/bin/phenix-canvas-apk";
    };
    canvas-sign = {
      type = "app";
      program = "${signLocal}/bin/phenix-canvas-sign";
    };
  };
  legacyPackages.${system} = { inherit mkPhenixCanvas canvasPlugins; };
  checks.${system} = {
    inherit tests scenarios plugins;
    qt = qtChecks;
    control = controlChecks;
    render = renderChecks;
  };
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
}
