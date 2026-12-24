# A flake check calls this with `flake` and `system`. Standalone:
#   nix eval --impure --raw --expr "import ./tools/<this file> { }"
{
  flake ? builtins.getFlake (toString ../.),
  system ? builtins.currentSystem,
}:
let
  lib = flake.inputs.nixpkgs.lib;
  eval =
    modules:
    (lib.nixosSystem {
      inherit system;
      modules = [
        ({ pkgs, ... }: {
          system.stateVersion = "26.05";
          services.displayManager.sessionPackages = [
            (
              (pkgs.writeTextDir "share/wayland-sessions/fixture.desktop" ''
                [Desktop Entry]
                Type=Application
                Name=Fixture session
                Exec=${lib.getExe' pkgs.coreutils "sleep"} infinity
              '').overrideAttrs
                (_: {
                  passthru.providedSessions = [ "fixture" ];
                })
            )
          ];
        })
      ]
      ++ modules;
    }).config;
  standalone = eval [
    flake.nixosModules.phenixGreeter
    flake.nixosModules.phenixLock
    {
      services.displayManager = {
        phenix.enable = true;
        defaultSession = "fixture";
        hiddenUsers = [ "hidden-demo" ];
      };
      services.xserver.xkb.layout = "de";
      programs.phenix-lock = {
        enable = true;
        background = "blurred";
      };
    }
  ];
  defaults = eval [
    flake.nixosModules.phenixGreeter
    flake.nixosModules.phenixLock
  ];
  preset = eval [
    flake.nixosModules.hyprland
    {
      phenix.de.hyprland = {
        enable = true;
        screenLock.enable = true;
      };
    }
  ];
  override = eval [
    flake.nixosModules.hyprland
    {
      phenix.de.hyprland = {
        enable = true;
        screenLock.enable = true;
      };
      services.displayManager = {
        phenix.enable = true;
        defaultSession = "fixture";
      };
      programs.phenix-lock.enable = true;
    }
  ];
  customIdle = eval [
    flake.nixosModules.phenixLock
    {
      programs.phenix-lock.enable = true;
      services.hypridle.enable = false;
    }
  ];
  conflictingLogin = eval [
    flake.nixosModules.phenixGreeter
    {
      services.displayManager.phenix.enable = true;
      services.greetd.settings.initial_session = {
        command = "/bin/false";
        user = "demo";
      };
    }
  ];
  automatic = eval [
    flake.nixosModules.phenixGreeter
    {
      users.users.demo.isNormalUser = true;
      services.displayManager = {
        phenix.enable = true;
        defaultSession = "fixture";
        autoLogin = {
          enable = true;
          user = "demo";
        };
      };
    }
  ];
  keyring = eval [
    flake.nixosModules.phenixKeyring
    {
      programs.phenix-keyring.enable = true;
      xdg.portal.enable = true;
    }
  ];
  withoutKeyring = eval [ flake.nixosModules.phenixKeyring ];
  standaloneUnit = standalone.systemd.user.services.phenix-lock;
  initialSession = automatic.services.greetd.settings.initial_session;
  defaultCommand = standalone.services.greetd.settings.default_session.command;
in
assert !defaults.services.greetd.enable;
assert !defaults.programs.phenix-lock.enable;
assert !(defaults.systemd.user.services ? phenix-lock);
assert standalone.services.greetd.enable;
assert !(standalone.services.greetd.settings ? initial_session);
assert initialSession.user == "demo";
assert lib.hasInfix "phenix-greetd-session" initialSession.command;
# NixOS assertion messages can assume their assertion failed. Inspect only failures.
assert
  !(builtins.any (
    check: !check.assertion && lib.hasInfix "Phenix automatic login" check.message
  ) automatic.assertions);
assert standalone.systemd.services.greetd.environment.XKB_DEFAULT_LAYOUT == "de";
assert builtins.elem "XKB_DEFAULT_LAYOUT=de" standaloneUnit.serviceConfig.Environment;
assert standalone.services.displayManager.enable;
assert !standalone.services.xserver.enable;
assert !standalone.programs.hyprland.enable;
assert lib.hasInfix "phenix-greeter-launcher" defaultCommand;
assert builtins.elem "hidden-demo" (
  builtins.fromJSON standalone.systemd.services.greetd.environment.PHENIX_GREETER_HIDDEN_USERS
);
assert !standalone.security.pam.services.greetd.allowNullPassword;
assert !standalone.security.pam.services.phenix-lock.allowNullPassword;
assert builtins.elem "PHENIX_LOCK_BACKGROUND=blurred" standaloneUnit.serviceConfig.Environment;
assert standaloneUnit.unitConfig.ConditionEnvironment == "WAYLAND_DISPLAY";
assert standalone.services.hypridle.enable;
assert lib.head standalone.systemd.user.services.hypridle.serviceConfig.ExecStart == "";
assert lib.hasInfix " --config " (
  lib.last standalone.systemd.user.services.hypridle.serviceConfig.ExecStart
);
assert lib.head preset.systemd.user.services.hypridle.serviceConfig.ExecStart == "";
assert !customIdle.services.hypridle.enable && customIdle.systemd.user.services ? phenix-lock;
assert preset.services.displayManager.sddm.enable && !preset.services.greetd.enable;
assert preset.programs.hyprlock.enable && !(preset.systemd.user.services ? phenix-lock);
assert override.services.greetd.enable && !override.services.displayManager.sddm.enable;
assert override.services.displayManager.defaultSession == "fixture";
assert override.programs.phenix-lock.enable && !override.programs.hyprlock.enable;
assert !(override.systemd.user.services ? phenix-hyprlock);
assert builtins.any (
  check: !check.assertion && lib.hasInfix "initial_session" check.message
) conflictingLogin.assertions;
assert !withoutKeyring.services.oo7.enable;
assert keyring.services.oo7.enable && !keyring.services.gnome.gnome-keyring.enable;
assert keyring.security.pam.services.login.oo7.enable;
# Without this, oo7 opens GNOME's dialog instead of ours.
assert keyring.systemd.user.services.oo7-daemon.environment.XDG_CURRENT_DESKTOP == "KDE";
# A general portals.conf would hide the portals Hyprland selects, such as screen sharing.
assert !(keyring.environment.etc ? "xdg/xdg-desktop-portal/portals.conf");
assert lib.hasInfix "default=hyprland;gtk"
  keyring.environment.etc."xdg/xdg-desktop-portal/hyprland-portals.conf".text;
"Auth modules: standalone, opt-in defaults, main options, separate PAM, and Hyprland preset choices passed"
