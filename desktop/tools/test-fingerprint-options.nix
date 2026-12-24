# A flake check calls this with `flake` and `system`. Standalone:
#   nix eval --impure --raw --expr "import ./tools/<this file> { }"
{
  flake ? builtins.getFlake (toString ../.),
  system ? builtins.currentSystem,
}:
let
  lib = flake.inputs.nixpkgs.lib;
  eval =
    { useReader, useFingerprint }:
    (lib.nixosSystem {
      inherit system;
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
  defaultLogin = default.security.pam.services.login;
  enabledLogin = enabled.security.pam.services.login;
  fingerprint = enabledLogin.rules.auth.fprintd;
in
assert !default.security.pam.services.greetd.fprintAuth;
assert lib.hasInfix "substack login" default.security.pam.services.greetd.text;
assert lib.hasInfix "pam_unix.so" defaultLogin.text;
assert !lib.hasInfix "pam_fprintd.so" defaultLogin.text;
assert default.systemd.services.greetd.environment.PHENIX_GREETER_FINGERPRINT == "0";
assert enabled.systemd.services.greetd.environment.PHENIX_GREETER_FINGERPRINT == "1";
assert fingerprint.enable;
assert fingerprint.control == "sufficient";
assert fingerprint.order < enabledLogin.rules.auth.unix.order;
assert builtins.elem "max-tries=1" fingerprint.args;
assert builtins.elem "timeout=8" fingerprint.args;
assert lib.hasInfix "pam_unix.so" enabledLogin.text;
assert lib.hasInfix "pam_fprintd.so" enabledLogin.text;
assert
  enabledLogin.rules.auth.unix.enable && !enabled.security.pam.services.greetd.allowNullPassword;
assert builtins.any (
  check:
  !check.assertion && check.message == "Phenix fingerprint sign-in requires services.fprintd.enable."
) noService.assertions;
"Phenix opt-in fingerprint probe and bounded greetd PAM fallback configuration passed"
