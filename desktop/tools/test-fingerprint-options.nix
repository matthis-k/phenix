let
  flake = builtins.getFlake (toString ../.);
  lib = flake.inputs.nixpkgs.lib;
  eval =
    { useReader, useFingerprint }:
    (lib.nixosSystem {
      system = builtins.currentSystem;
      modules = [
        flake.nixosModules.hyprland
        {
          phenix.de.hyprland = {
            enable = true;
            displayManager = {
              backend = "phenix";
              fingerprint.enable = useFingerprint;
            };
          };
          services.fprintd.enable = useReader;
          system.stateVersion = "26.05";
        }
      ];
    }).config;
  default = eval {
    useReader = true;
    useFingerprint = false;
  };
  enabled = eval {
    useReader = true;
    useFingerprint = true;
  };
  noService = eval {
    useReader = false;
    useFingerprint = true;
  };
  pam = enabled.security.pam.services.greetd;
  fingerprint = pam.rules.auth.fprintd;
in
assert !default.security.pam.services.greetd.fprintAuth;
assert lib.hasInfix "substack login" default.security.pam.services.greetd.text;
assert lib.hasInfix "pam_unix.so" default.security.pam.services.login.text;
assert !lib.hasInfix "pam_fprintd.so" default.security.pam.services.greetd.text;
assert default.systemd.services.greetd.environment.PHENIX_GREETER_FINGERPRINT == "0";
assert enabled.systemd.services.greetd.environment.PHENIX_GREETER_FINGERPRINT == "1";
assert fingerprint.enable;
assert fingerprint.control == "sufficient";
assert fingerprint.order < pam.rules.auth.unix.order;
assert builtins.elem "max-tries=1" fingerprint.args;
assert builtins.elem "timeout=8" fingerprint.args;
assert pam.rules.auth.unix.enable && !pam.allowNullPassword;
assert builtins.any (
  check:
  !check.assertion && check.message == "Phenix fingerprint sign-in requires services.fprintd.enable."
) noService.assertions;
"Phenix opt-in fingerprint probe and bounded greetd PAM fallback configuration passed"
