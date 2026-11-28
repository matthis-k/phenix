{
  description = "Phenix Canvas — standalone Rust canvas, Android APK and developer shell";

  inputs = {
    nixpkgs.url = "github:nixos/nixpkgs/nixos-unstable";
    rust-overlay.url = "github:oxalica/rust-overlay";
    rust-overlay.inputs.nixpkgs.follows = "nixpkgs";
  };

  outputs = { self, nixpkgs, rust-overlay, ... }:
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
          pkgs.rustPlatform.cargoSetupHook pkgs.qt6.wrapQtAppsHook ];
        buildInputs = [ pkgs.qt6.qtbase pkgs.qt6.qtdeclarative ];
        cmakeDir = "../apps/qt";
        CARGO_NET_OFFLINE = "true";
        doCheck = true;
        checkPhase = ''
          runHook preCheck
          export HOME="$TMPDIR/canvas-test-home"
          export XDG_CACHE_HOME="$HOME/.cache"
          mkdir -p "$XDG_CACHE_HOME/fontconfig"
          cat > "$HOME/fonts.conf" <<EOF
          <?xml version="1.0"?>
          <!DOCTYPE fontconfig SYSTEM "urn:fontconfig:fonts.dtd">
          <fontconfig>
            <dir>${pkgs.dejavu_fonts}/share/fonts</dir>
            <cachedir>$XDG_CACHE_HOME/fontconfig</cachedir>
          </fontconfig>
          EOF
          export FONTCONFIG_FILE="$HOME/fonts.conf"
          export CANVAS_RENDER_ARTIFACT_DIR="$PWD/render-checks"
          # Match the installed application's Qt wrapper in the build sandbox.
          # The unwrapped binary otherwise may not discover split QML modules.
          export QT_PLUGIN_PATH="${pkgs.qt6.qtbase}/${pkgs.qt6.qtbase.qtPluginPrefix}:${pkgs.qt6.qtdeclarative}/${pkgs.qt6.qtbase.qtPluginPrefix}:''${QT_PLUGIN_PATH:-}"
          export QML_IMPORT_PATH="${pkgs.qt6.qtdeclarative}/${pkgs.qt6.qtbase.qtQmlPrefix}:${pkgs.qt6.qtbase}/${pkgs.qt6.qtbase.qtQmlPrefix}:''${QML_IMPORT_PATH:-}"
          ctest --verbose --output-on-failure || { cat Testing/Temporary/LastTest.log; exit 1; }
          runHook postCheck
        '';
        postInstall = ''
          mkdir -p "$out/share/phenix-canvas/render-checks"
          cp render-checks/*.png "$out/share/phenix-canvas/render-checks/"
        '';
        meta.mainProgram = "phenix-canvas";
      };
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
      tests = pkgs.stdenv.mkDerivation {
        pname = "phenix-canvas-tests";
        version = "0.1.0";
        inherit src cargoDeps;
        nativeBuildInputs = [ rust pkgs.rustPlatform.cargoSetupHook ];
        dontConfigure = true;
        buildPhase = "cargo test --workspace --locked --offline";
        installPhase = "touch $out";
      };
    in {
      packages.${system} = { inherit apk; apk-unsigned = apkUnsigned; qt = qtApp; default = apk; };
      apps.${system}.sign = {
        type = "app";
        program = "${signLocal}/bin/phenix-canvas-sign";
      };
      checks.${system} = { inherit tests apk; qt = qtApp; };
      devShells.${system}.default = pkgs.mkShell (env // {
        packages = tools;
      });
    };
}
