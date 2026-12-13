{
  inputs,
  pkgs,
  cfg,
  keyboard,
}:
let
  system = pkgs.stdenv.hostPlatform.system;
  hyprlandPackages = inputs.hyprland.packages.${system};

  configuredPackage = inputs.self.lib.phenixHyprlandWrapper.wrap {
    pkgs = inputs.nixpkgs.legacyPackages.${system};
    configDirectory = ../../configs/hypr;
    package = hyprlandPackages.hyprland;
    luaVariables = {
      monitors = cfg.monitors;
      keyboard = {
        inherit (keyboard)
          layout
          variant
          model
          options
          ;
      };
    };
  };

  selectedPackage = if cfg.monitors == null then cfg.package else configuredPackage;

  # Upstream removed the installed Fish file in 0.57. Use our completion
  # which reads commands from the running hyprctl version instead.
  hyprctlFishCompletion = pkgs.runCommand "hyprctl-fish-completion" { } ''
    install -Dm644 ${../../configs/fish/completions/hyprctl.fish} \
      "$out/share/fish/vendor_completions.d/hyprctl.fish"
  '';
in
{
  inherit
    configuredPackage
    hyprctlFishCompletion
    hyprlandPackages
    selectedPackage
    ;
}
