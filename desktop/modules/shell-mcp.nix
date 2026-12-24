# A development tool that lets an agent use the shell. No desktop contains it.
_: {
  perSystem =
    {
      lib,
      pkgs,
      self',
      system,
      ...
    }:
    let
      server = pkgs.rustPlatform.buildRustPackage {
        pname = "shell-mcp";
        version = "0.1.0";
        src = lib.fileset.toSource {
          root = ../tools/shell-mcp;
          fileset = lib.fileset.unions [
            ../tools/shell-mcp/Cargo.toml
            ../tools/shell-mcp/Cargo.lock
            ../tools/shell-mcp/src
          ];
        };
        cargoLock.lockFile = ../tools/shell-mcp/Cargo.lock;
        nativeBuildInputs = [ pkgs.pkg-config ];
        buildInputs = [
          pkgs.gst_all_1.gstreamer
          pkgs.gst_all_1.gst-plugins-base
        ];
        meta.mainProgram = "shell-mcp";
      };
      # Programs only know where things are within their windows. Upstream Sway
      # does not tell where it put the windows of a shell.
      sway = pkgs.sway.override {
        sway-unwrapped = pkgs.sway-unwrapped.overrideAttrs (previous: {
          patches = (previous.patches or [ ]) ++ [ ./patches/sway-surfaces.patch ];
        });
      };
      fonts = pkgs.makeFontsConf { fontDirectories = [ pkgs.dejavu_fonts ]; };
      # Only what `src/shared/video.rs` uses: GStreamer reads every plugin it
      # finds at its first start.
      gstreamer =
        let
          plugin = package: name: {
            name = "libgst${name}.so";
            path = "${lib.getLib package}/lib/gstreamer-1.0/libgst${name}.so";
          };
        in
        pkgs.linkFarm "shell-mcp-gstreamer" [
          (plugin pkgs.gst_all_1.gstreamer "coreelements")
          (plugin pkgs.gst_all_1.gst-plugins-base "app")
          (plugin pkgs.gst_all_1.gst-plugins-base "videoconvertscale")
          (plugin pkgs.gst_all_1.gst-plugins-good "png")
          (plugin pkgs.pipewire "pipewire")
        ];
      accessibility = "${pkgs.at-spi2-core}/share/dbus-1/services";
    in
    {
      packages.shell-mcp = pkgs.writeShellApplication {
        name = "shell-mcp";
        runtimeInputs = [
          pkgs.bash
          pkgs.bubblewrap
          pkgs.coreutils
          pkgs.dbus
          pkgs.glib
          pkgs.grim
          pkgs.libnotify
          pkgs.procps
          sway
        ];
        text = ''
          if [ ! -e /etc/fonts/fonts.conf ]; then
            export FONTCONFIG_FILE="''${FONTCONFIG_FILE:-${fonts}}"
          fi
          export GST_PLUGIN_SYSTEM_PATH_1_0=${gstreamer}
          export GST_REGISTRY_FORK=no
          exec ${lib.getExe server} --shell ${lib.getExe self'.packages.phenix-shell} \
            --accessibility ${accessibility} "$@"
        '';
      };
      # Real Hyprland with its portal, which needs a graphics device.
      packages.phenix-share-vm = import ../tools/shell-mcp/tests/share-vm.nix {
        inherit pkgs;
        inherit (self'.packages) shell-mcp;
      };
      checks = lib.optionalAttrs (system == "x86_64-linux") {
        # Every kind of input with a small shell, then the Phenix shell. The
        # build is a sandbox already, and may not start another one.
        shell-mcp =
          pkgs.runCommand "phenix-shell-mcp"
            {
              nativeBuildInputs = [ pkgs.python3 ];
              LANG = "C.UTF-8";
            }
            ''
              export HOME="$TMPDIR"
              python3 ${../tools/shell-mcp/tests}/session.py ${lib.getExe self'.packages.shell-mcp} \
                ${lib.getExe self'.packages.quickshell} ${accessibility} --no-sandbox
              python3 ${../tools/shell-mcp/tests}/session.py --phenix \
                ${lib.getExe self'.packages.shell-mcp} --no-sandbox
              touch "$out"
            '';
      };
    };
}
