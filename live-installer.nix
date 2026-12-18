{ inputs, ... }:
let
  hosts = inputs.phenix-hosts;
  inventory = import (hosts.outPath + "/modules/inventory.nix");
  userName = inventory.primaryUser;
  hostName = "${userName}-elitebook-phenix";
  # Use the same signed upstream caches for ISO builds, the live installer,
  # and the installed system. No global accept-flake-config or signature bypass.
  cacheConfig = (import ./flake.nix).nixConfig;
  cachePolicy = {
    nix.settings = {
      substituters = [ "https://cache.nixos.org/" ] ++ cacheConfig.extra-substituters;
      trusted-public-keys = [
        "cache.nixos.org-1:6NCHdD59X431o0gWypbMrAURkbJ16ZPMQFGspcDShjY="
      ] ++ cacheConfig.extra-trusted-public-keys;
    };
  };
  desktop =
    {
      config,
      lib,
      pkgs,
      ...
    }:
    {
      imports = [
        cachePolicy
        inputs.phenix-de.nixosModules.desktop
        inputs.phenix-hosts.nixosModules.homeManager
        inputs.phenix-hosts.nixosModules.audio
      ];
      options.phenix.installer.user = lib.mkOption {
        type = lib.types.str;
        description = "Normal user for the portable Phenix desktop profile.";
      };
      config = {
        nix.settings.experimental-features = [
          "nix-command"
          "flakes"
        ];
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
        # Phenix uses its own greeter, not Stylix's obsolete ReGreet target.
        stylix.targets.regreet.enable = lib.mkForce false;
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
            home = {
              packages = [
                inputs.phenix-nvim.packages.${pkgs.stdenv.hostPlatform.system}.nvim-nix
              ];
              stateVersion = config.system.stateVersion;
              file.".config/hypr/nix-import.lua".source = pkgs.runCommand "phenix-hyprland-live-import" { } ''
                ln -s /run/phenix/hypr/nix-import.lua "$out"
              '';
            };
          };
        };
      };
    };
  # New host: reuse the laptop's common workstation policy, never its
  # hard-coded storage, resume device, or machine-specific hardware.
  installed =
    { config, lib, ... }:
    {
      imports = [
        cachePolicy
        hosts.nixosModules.workstation
        (hosts.outPath + "/modules/nixos/boot/common.nix")
        (hosts.outPath + "/modules/nixos/users-matthisk.nix")
      ];

      options.phenix.installer.provisionedIdentity = lib.mkEnableOption "provisioned SOPS identity";
      config = {
        networking.hostName = hostName;
        phenix = {
          host.role = "laptop";
          de.hyprland = {
            displayManager.backend = "phenix";
            monitors = [ { output = ""; } ];
            enableRuntimeLuaImport = true;
          };
          sops.enable = lib.mkForce config.phenix.installer.provisionedIdentity;
          nordvpn = {
            technology = "OPENVPN";
            connectByDefault = config.phenix.installer.provisionedIdentity;
          };
        };

        # Keep passwords installed by Calamares, rather than copying the old
        # laptop hash. Without an age identity, omit SOPS secrets but retain
        # the normal workstation services and public-key-only SSH policy.
        sops.secrets = lib.mkIf (!config.phenix.installer.provisionedIdentity) (lib.mkForce { });
        users.mutableUsers = true;
        users.users.${userName}.extraGroups = [
          "video"
          "audio"
        ];
        services.displayManager.autoLogin.enable = lib.mkForce (config.boot.initrd.luks.devices != { });
        services.displayManager.autoLogin.user = userName;
        stylix.targets.regreet.enable = lib.mkForce false;

        # Until the new host is enrolled in the workspace, rebuild the local
        # generated flake rather than falling back to an old host configuration.
        home-manager.users.${userName} = {
          imports = [ hosts.homeModules.matthisk ];
          home.sessionVariables.PHENIX_FLAKE = lib.mkForce "/etc/nixos";
        };
      };
    };
  live =
    {
      lib,
      pkgs,
      modulesPath,
      ...
    }:
    let
      targetCacheArgs = lib.escapeShellArgs [
        "--option"
        "extra-substituters"
        (lib.concatStringsSep " " cacheConfig.extra-substituters)
        "--option"
        "extra-trusted-public-keys"
        (lib.concatStringsSep " " cacheConfig.extra-trusted-public-keys)
      ];
      targetInstaller = pkgs.writeShellApplication {
        name = "phenix-install-target";
        runtimeInputs = [
          pkgs.btrfs-progs
          pkgs.coreutils
          pkgs.gawk
          pkgs.util-linux
        ];
        text = ''
          export NIXOS_INSTALL=${lib.getExe pkgs.nixos-install}
          cache_args=(${targetCacheArgs})
        ''
        + builtins.readFile ./installer/install-target.sh;
      };
      installerRoot = pkgs.writeShellApplication {
        name = "phenix-installer-root";
        runtimeInputs = [
          pkgs.gnupg
          pkgs.coreutils
        ];
        text = builtins.readFile ./installer/launch-root.sh + ''
          ${lib.getExe pkgs.calamares-nixos} "$@" </dev/null
        '';
      };
      verifyMedia = pkgs.writeShellApplication {
        name = "phenix-verify-media";
        runtimeInputs = [
          pkgs.coreutils
          pkgs.findutils
          pkgs.util-linux
        ];
        text = ''
          test "$(findmnt -no FSTYPE --mountpoint /nix/.ro-store)" = squashfs
          printf 'Reading the live Nix store to detect decompression and I/O errors...\n' >&2
          find /nix/.ro-store -xdev -type f -print0 | xargs -0 -r cat >/dev/null
          printf 'Live media verification passed.\n' >&2
        '';
      };
      installer = pkgs.writeShellApplication {
        name = "phenix-installer";
        runtimeInputs = [
          pkgs.xhost
          pkgs.kdePackages.kdialog
        ];
        text = ''
          # Catch the physical EliteBook's read failure before partitioning.
          if [[ "''${1:-}" == --skip-media-check ]]; then
            shift
          else
            kdialog --passivepopup "Checking live media before installation. This may take a few minutes." 15 || true
            if ! ${lib.getExe verifyMedia}; then
              kdialog --error "Live media read or decompression failed. Check the ISO, storage or RAM before installing."
              exit 1
            fi
          fi
          # Calamares applies keyboard settings via X11. Keep its privileged GUI
          # on XWayland rather than passing the root process a native Wayland socket.
          xhost +SI:localuser:root >/dev/null
          trap 'xhost -SI:localuser:root >/dev/null || true' EXIT
          if test -f /iso/phenix/identity.gpg; then
            kdialog --password "Unlock the private Phenix ISO identity" |
              sudo -n -E env QT_QPA_PLATFORM=xcb ${lib.getExe installerRoot} "$@"
          else
            sudo -n -E env QT_QPA_PLATFORM=xcb ${lib.getExe installerRoot} "$@"
          fi
        '';
      };
    in
    {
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
      services = {
        xserver.xkb.layout = "de";
        displayManager.autoLogin = {
          enable = true;
          user = "nixos";
        };
        openssh.enable = lib.mkForce false;
        qemuGuest.enable = true;
      };
      console.keyMap = "de";
      isoImage.compressImage = false;
      # A RAM-only safety net for low-memory live sessions; larger encrypted
      # target swap is managed only for the duration of nixos-install.
      zramSwap.enable = true;
      zramSwap.memoryPercent = 50;
      programs.phenix-lock.enable = lib.mkForce false;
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
        targetInstaller
        verifyMedia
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
            nativeBuildInputs = (old.nativeBuildInputs or [ ]) ++ [ final.python3 ];
            postPatch = (old.postPatch or "") + ''
              python3 ${./installer/patch-calamares.py} ${inputs.self.outPath} ${lib.escapeShellArg userName} ${lib.escapeShellArg hostName} ${lib.escapeShellArg (lib.getExe targetInstaller)}
            '';
          });
        })
      ];
    };
in
{
  flake = {
    nixosModules = {
      installerDesktop = desktop;
      installerLaptop = installed;
    };
    nixosConfigurations.phenix-live = inputs.nixpkgs.lib.nixosSystem {
      system = "x86_64-linux";
      modules = [ live ];
    };
  };
  perSystem =
    {
      system,
      lib,
      pkgs,
      ...
    }:
    let
      buildLiveIso = pkgs.writeShellApplication {
        name = "build-live-iso";
        runtimeInputs = [
          pkgs.nix
          pkgs.gnupg
          pkgs.xorriso
          pkgs.squashfsTools
          pkgs.coreutils
        ];
        text = ''
          export PHENIX_ISO_FLAKE=${lib.escapeShellArg (toString inputs.self.outPath)}
        ''
        + builtins.readFile ./installer/build-live-iso.sh;
      };
    in
    {
      packages = lib.optionalAttrs (system == "x86_64-linux") {
        live-iso = inputs.self.nixosConfigurations.phenix-live.config.system.build.isoImage;
        build-live-iso = buildLiveIso;
      };
      apps = lib.optionalAttrs (system == "x86_64-linux") {
        build-live-iso = {
          type = "app";
          program = lib.getExe buildLiveIso;
        };
      };
    };
}
