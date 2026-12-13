{ inputs }:
{
  config,
  lib,
  pkgs,
  ...
}:
let
  dm = config.services.displayManager;
  cfg = dm.phenix;
  fingerprint = cfg.fingerprint.enable;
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
  sessionDir = "${dm.sessionData.desktops}/share/wayland-sessions";
  defaultSession = if dm.defaultSession == null then "" else dm.defaultSession;
  keyboard = config.services.xserver.xkb;
  primary = value: lib.head (lib.splitString "," value);
  inherit (inputs.self.packages.${pkgs.stdenv.hostPlatform.system})
    phenix-greeter
    phenix-greeter-sessions
    ;
  session = pkgs.writeShellScript "phenix-greetd-session" ''
    exec ${lib.getExe phenix-greeter-sessions} launch ${lib.escapeShellArg sessionDir} ${lib.escapeShellArg defaultSession}
  '';
in
{
  options.services.displayManager.phenix = {
    enable = lib.mkEnableOption "the Phenix Wayland greeter backed by greetd";
    fingerprint.enable = lib.mkEnableOption "optional fingerprint sign-in with password fallback";
  };

  config = lib.mkIf cfg.enable {
    assertions = [
      {
        assertion = !config.services.displayManager.autoLogin.enable;
        message = "Disable displayManager.autoLogin before trying the opt-in Phenix greeter.";
      }
      {
        assertion = !(config.services.greetd.settings ? initial_session);
        message = "Phenix greeter does not support greetd.settings.initial_session (automatic sign-in).";
      }
      {
        assertion = !dm.sddm.enable;
        message = "Disable SDDM before enabling services.displayManager.phenix.";
      }
      {
        assertion = dm.sessionPackages != [ ];
        message = "Phenix greeter needs a Wayland session in services.displayManager.sessionPackages.";
      }
    ]
    ++ lib.optionals fingerprint [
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

    systemd.services.greetd.environment = config.i18n.extraLocaleSettings // {
      XKB_DEFAULT_LAYOUT = primary keyboard.layout;
      XKB_DEFAULT_VARIANT = primary keyboard.variant;
      XKB_DEFAULT_MODEL = keyboard.model;
      XKB_DEFAULT_OPTIONS = keyboard.options;
      PHENIX_GREETER_HIDDEN_USERS = builtins.toJSON config.services.displayManager.hiddenUsers;
      LANG = config.i18n.defaultLocale;
      PHENIX_GREETER_FINGERPRINT = if fingerprint then "1" else "0";
    };

    security.pam.services.greetd = {
      allowNullPassword = lib.mkForce false;
      # nixpkgs normally inherits the global fprintd setting; an installed reader
      # must not silently change the Phenix authentication flow.
      fprintAuth = fingerprint;
    }
    // lib.optionalAttrs fingerprint {
      rules.auth.fprintd.settings = {
        max-tries = 1;
        timeout = 8;
      };
    };

    services = {
      accounts-daemon.enable = true;
      greetd = {
        enable = true;
        settings.default_session.command = lib.escapeShellArgs [
          (lib.getExe pkgs.cage)
          "--"
          (lib.getExe phenix-greeter)
          (toString session)
          sessionDir
          defaultSession
        ];
      };
    };
  };
}
