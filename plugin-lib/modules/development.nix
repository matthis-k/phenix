_: {
  perSystem =
    { pkgs, ... }:
    {
      devShells.default = pkgs.mkShell {
        name = "phenix-plugins-dev";
        packages = [
          pkgs.cargo
          pkgs.clippy
          pkgs.git
          pkgs.rustc
          pkgs.rustfmt
          pkgs.stdenv.cc
        ];
      };
    };
}
