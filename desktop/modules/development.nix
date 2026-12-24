_: {
  perSystem =
    { config, pkgs, ... }:
    {
      devShells.default = pkgs.mkShell {
        name = "phenix-de-dev";
        packages = [
          pkgs.git
          pkgs.kdePackages.qtdeclarative
          pkgs.lua
          pkgs.nix
          config.packages.quickshell
        ];
        QML_IMPORT_PATH = "${config.packages.phenix-qml-style}/${pkgs.kdePackages.qtbase.qtQmlPrefix}";
      };
    };
}
