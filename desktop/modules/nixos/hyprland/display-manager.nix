{ inputs }:
{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.phenix.de.hyprland;
  dm = cfg.displayManager;
  phenix = dm.enable && dm.backend == "phenix";
  fingerprint = dm.fingerprint.enable;
  greeterPam = config.security.pam.services.greetd;
  hasLaterRequiredFactor = lib.any (
    rule:
    rule.enable
    && rule.order > greeterPam.rules.auth.fprintd.order
    && rule.order < greeterPam.rules.auth.unix.order
    && !(builtins.elem rule.control [
      "optional"
      "sufficient"
    ])
  ) (builtins.attrValues greeterPam.rules.auth);
  sessionDir = "${config.services.displayManager.sessionData.desktops}/share/wayland-sessions";
  keyboard = config.services.xserver.xkb;
  primary = value: lib.head (lib.splitString "," value);
  greeter = inputs.self.packages.${pkgs.stdenv.hostPlatform.system}.phenix-greeter;
  session = pkgs.writeShellScript "phenix-greetd-session" ''
    exec ${lib.getExe pkgs.uwsm} start -- hyprland.desktop
  '';
in
{
  config = lib.mkIf cfg.enable {
    assertions =
      lib.optionals phenix [
        {
          assertion = !config.services.displayManager.autoLogin.enable;
          message = "Disable displayManager.autoLogin before trying the opt-in Phenix greeter.";
        }
      ]
      ++ lib.optionals (phenix && fingerprint) [
        {
          assertion = config.services.fprintd.enable;
          message = "Phenix fingerprint sign-in requires services.fprintd.enable.";
        }
        {
          assertion = greeterPam.useDefaultRules && greeterPam.unixAuth && greeterPam.rules.auth.unix.enable;
          message = "Phenix fingerprint sign-in requires the default greetd PAM stack with password fallback.";
        }
        {
          assertion = !greeterPam.useDefaultRules || !hasLaterRequiredFactor;
          message = "Phenix fingerprint sign-in cannot skip a required factor in the greetd PAM stack.";
        }
      ];

    systemd.services.greetd.environment = lib.mkIf phenix {
      XKB_DEFAULT_LAYOUT = primary keyboard.layout;
      XKB_DEFAULT_VARIANT = primary keyboard.variant;
      XKB_DEFAULT_MODEL = keyboard.model;
      XKB_DEFAULT_OPTIONS = keyboard.options;
      PHENIX_GREETER_HIDDEN_USERS = builtins.toJSON config.services.displayManager.hiddenUsers;
      LANG = config.i18n.defaultLocale;
      PHENIX_GREETER_FINGERPRINT = if fingerprint then "1" else "0";
    };

    security.pam.services.greetd = lib.mkIf phenix {
      allowNullPassword = lib.mkForce false;
      # nixpkgs normally inherits the global fprintd setting; an installed reader
      # must not silently change the Phenix authentication flow.
      fprintAuth = fingerprint;
      rules.auth.fprintd.settings = lib.mkIf fingerprint {
        max-tries = 1;
        timeout = 8;
      };
    };

    services = {
      accounts-daemon.enable = lib.mkIf phenix true;
      xserver.enable = true;

      displayManager = lib.mkIf dm.enable {
        defaultSession = "hyprland-uwsm";
        sddm = lib.mkIf (dm.backend == "sddm") {
          enable = true;
          wayland.enable = true;
        };
      };

      greetd = lib.mkIf phenix {
        enable = true;
        settings.default_session.command = "${lib.getExe pkgs.cage} -- ${lib.getExe greeter} ${session} ${sessionDir} hyprland-uwsm";
      };
    };
  };
}
