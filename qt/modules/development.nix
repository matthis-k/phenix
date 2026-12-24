_: {
  perSystem =
    { pkgs, ... }:
    {
      devShells.default = pkgs.mkShell {
        name = "phenix-qt-lib-dev";
        packages = [
          pkgs.bash
          pkgs.cmake
          pkgs.coreutils
          pkgs.fontconfig
          pkgs.git
          pkgs.kdePackages.qtbase
          pkgs.kdePackages.qtdeclarative
          pkgs.ninja
        ];
      };
    };
}
