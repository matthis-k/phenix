{ inputs }:
{
  config,
  lib,
  pkgs,
  ...
}:
let
  dm = config.services.displayManager;
  auto = dm.autoLogin;
  unlockOnBoot =
    config.programs.phenix-keyring.useBootPassphrase
    && dm.phenix.enable
    && auto.enable
    && auto.user != null;
  pam = "${pkgs.pam}/lib/security";
  inherit (inputs.self.packages.${pkgs.stdenv.hostPlatform.system})
    phenix-keyring-unlock
    phenix-secret-prompt
    ;
in
{
  options.programs.phenix-keyring.enable = lib.mkEnableOption ''
    a keyring for application sign-ins (the Secret Service), with a password
    dialog in the Phenix style. oo7 stores the secrets and takes over what GNOME
    Keyring stored. Logging in with a password unlocks it; after an automatic
    login it asks once, if anything is stored
  '';

  options.programs.phenix-keyring.useBootPassphrase = lib.mkEnableOption ''
    forwarding the cached LUKS passphrase to the Phenix autologin user's
    oo7 daemon at session startup. Only enable this for a trusted user
    whose keyring password matches the disk passphrase
  '';

  config = lib.mkIf config.programs.phenix-keyring.enable {
    # greetd skips authentication for its initial session. After login starts
    # the user's services, run loadkey and oo7 in a separate PAM transaction
    # so the boot passphrase never authenticates a login.
    systemd.services.greetd.serviceConfig.KeyringMode = lib.mkIf unlockOnBoot (lib.mkForce "inherit");
    security.pam.services = lib.mkIf unlockOnBoot {
      greetd.rules.session =
        let
          loginOrder = config.security.pam.services.greetd.rules.session.login.order;
        in
        {
          autologin-user = {
            order = loginOrder + 1;
            control = "[success=ignore default=1]";
            modulePath = "${pam}/pam_succeed_if.so";
            args = [
              "quiet"
              "user"
              "="
              auto.user
            ];
          };
          unlock-keyring = {
            order = loginOrder + 2;
            control = "optional";
            modulePath = "${pam}/pam_exec.so";
            args = [
              "type=open_session"
              "quiet"
              "${pkgs.pamtester}/bin/pamtester"
              "phenix-keyring"
              auto.user
              "authenticate"
              "open_session"
              "close_session"
            ];
          };
        };

      # If the boot passphrase is unavailable or differs from the keyring
      # password, Phenix still offers its normal prompt.
      phenix-keyring.text = lib.mkForce ''
        auth requisite ${pam}/pam_rootok.so
        auth requisite ${pam}/pam_succeed_if.so quiet user = ${auto.user}
        auth required ${config.systemd.package}/lib/security/pam_systemd_loadkey.so
        auth optional ${pkgs.oo7-pam}/lib/security/pam_oo7.so
        account required ${pam}/pam_deny.so
        password required ${pam}/pam_deny.so
        session required ${pkgs.oo7-pam}/lib/security/pam_oo7.so auto_start
      '';
    };

    services = {
      # Only one program can provide the Secret Service.
      gnome.gnome-keyring.enable = false;
      oo7.enable = true;
      dbus.packages = [ phenix-secret-prompt ];
    };
    nixpkgs.overlays = [
      (_: prev: { oo7-server = import ../lib/oo7-server.nix prev.oo7-server; })
    ];
    # The portal names GNOME as its only desktop, so select it here. This file
    # replaces the one Hyprland ships, so it repeats the default from there.
    xdg.portal.config.hyprland = {
      default = [
        "hyprland"
        "gtk"
      ];
      "org.freedesktop.impl.portal.Secret" = [ "oo7-portal" ];
    };

    systemd.user.services = {
      # oo7 offers its Qt dialog interface to KDE only, and falls back to GNOME's.
      oo7-daemon.environment.XDG_CURRENT_DESKTOP = "KDE";
      phenix-secret-prompt = {
        description = "Password dialog for the keyring";
        partOf = [ "graphical-session.target" ];
        after = [ "graphical-session.target" ];
        unitConfig.ConditionEnvironment = "WAYLAND_DISPLAY";
        serviceConfig = {
          Type = "dbus";
          BusName = "org.kde.secretprompter";
          ExecStart = "${phenix-secret-prompt}/libexec/phenix-secret-prompt";
          LimitCORE = 0;
        };
      };
      phenix-keyring-unlock = {
        description = "Ask once for the keyring password after login";
        wantedBy = [ "graphical-session.target" ];
        partOf = [ "graphical-session.target" ];
        after = [
          "graphical-session.target"
          "oo7-daemon.service"
        ];
        unitConfig.ConditionEnvironment = "WAYLAND_DISPLAY";
        serviceConfig = {
          Type = "exec";
          ExecStart = lib.getExe phenix-keyring-unlock;
        };
      };
    };
  };
}
