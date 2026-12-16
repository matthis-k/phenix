{ inputs, ... }:
let
  desktop = { config, lib, pkgs, ... }: {
    imports = [
      inputs.phenix-de.nixosModules.desktop
      inputs.phenix-hosts.nixosModules.homeManager
      inputs.phenix-hosts.nixosModules.audio
    ];
    options.phenix.installer.user = lib.mkOption {
      type = lib.types.str;
      description = "Normal user for the portable Phenix desktop profile.";
    };
    config = {
      nix.settings.experimental-features = [ "nix-command" "flakes" ];
      nixpkgs.config.allowUnfreePredicate = lib.mkDefault (_: true);
      hardware.bluetooth.enable = true;
      services.udisks2.enable = true;
      programs.nix-ld.enable = true;
      environment.systemPackages = [ pkgs.kdePackages.dolphin ];
      nixpkgs.config.allowUnfree = lib.mkDefault true;
      phenix.de.hyprland = {
        displayManager.backend = "phenix";
        monitors = [ { output = ""; } ];
        enableRuntimeLuaImport = true;
      };
      services.displayManager.phenix.enable = true;
      programs.phenix-lock.enable = lib.mkDefault true;
      home-manager = {
        useGlobalPkgs = false;
        useUserPackages = true;
        users.${config.phenix.installer.user} = {
          imports = [
            inputs.phenix-de.homeModules.desktop
            inputs.phenix-hosts.homeModules.devTools
          ];
          phenix.devTools.enable = true;
          nixpkgs.config.allowUnfree = true;
          home.packages = [
            inputs.phenix-nvim.packages.${pkgs.stdenv.hostPlatform.system}.nvim-nix
            inputs.phenix-harness.packages.${pkgs.stdenv.hostPlatform.system}.default
          ];
          home.stateVersion = config.system.stateVersion;
          home.file.".config/hypr/nix-import.lua".source = pkgs.runCommand "phenix-hyprland-live-import" {} ''
            ln -s /run/phenix/hypr/nix-import.lua "$out"
          '';
        };
      };
    };
  };
  live = { lib, pkgs, modulesPath, ... }:
  let
    installer = pkgs.writeShellApplication {
      name = "phenix-installer";
      runtimeInputs = [ pkgs.xorg.xhost ];
      text = ''
        # Calamares applies keyboard settings via X11. Keep its privileged GUI
        # on XWayland rather than passing the root process a native Wayland socket.
        xhost +SI:localuser:root >/dev/null
        trap 'xhost -SI:localuser:root >/dev/null || true' EXIT
        sudo -E env QT_QPA_PLATFORM=xcb ${lib.getExe pkgs.calamares-nixos} "$@"
      '';
    };
  in {
    imports = [
      (modulesPath + "/installer/cd-dvd/installation-cd-graphical-base.nix")
      desktop
    ];

    phenix.installer.user = "nixos";
    networking.hostName = "phenix-live";
    image.baseName = lib.mkForce "phenix-live-x86_64";
    i18n.defaultLocale = "en_US.UTF-8";
    i18n.supportedLocales = [ "all" ];
    time.timeZone = "Europe/Berlin";
    services.xserver.xkb.layout = "de";
    console.keyMap = "de";
    isoImage.compressImage = false;
    services.displayManager.autoLogin = {
      enable = true;
      user = "nixos";
    };
    programs.phenix-lock.enable = lib.mkForce false;
    services.openssh.enable = lib.mkForce false;
    security.polkit.enablePkexecWrapper = true;
    programs.partition-manager.enable = true;
    environment.systemPackages = [
      pkgs.calamares-nixos
      pkgs.calamares-nixos-extensions
      pkgs.glibcLocales
      pkgs.gparted
      pkgs.git
      pkgs.xdotool
      installer
      (pkgs.makeDesktopItem {
        name = "phenix-installer";
        desktopName = "Installer";
        exec = "${lib.getExe installer}";
        icon = "system-installer";
        categories = [ "System" ];
      })
    ];
    nixpkgs.overlays = [
      (final: prev: {
        # Hide the upstream desktop entry: the live session has one safe launcher.
        calamares-nixos = prev.calamares-nixos.overrideAttrs (old: {
          postInstall = (old.postInstall or "") + ''
            for desktop in "$out"/share/applications/*.desktop; do
              test -f "$desktop" || continue
              printf '\\nNoDisplay=true\\n' >> "$desktop"
            done
          '';
        });
        calamares-nixos-extensions = prev.calamares-nixos-extensions.overrideAttrs (old: {
          nativeBuildInputs = (old.nativeBuildInputs or []) ++ [ final.python3 ];
          postPatch = (old.postPatch or "") + ''
            python3 ${./installer/patch-calamares.py} ${inputs.self.outPath}
          '';
        });
      })
    ];
  };
in {
  flake.nixosModules.installerDesktop = desktop;
  flake.nixosConfigurations.phenix-live = inputs.nixpkgs.lib.nixosSystem {
    system = "x86_64-linux";
    modules = [ live ];
  };
  perSystem = { system, lib, ... }: {
    packages = lib.optionalAttrs (system == "x86_64-linux") {
      live-iso = inputs.self.nixosConfigurations.phenix-live.config.system.build.isoImage;
    };
  };
}
