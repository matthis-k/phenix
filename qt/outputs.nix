inputs@{ flake-parts, ... }:
flake-parts.lib.mkFlake { inherit inputs; } {
  systems = [
    "x86_64-linux"
    "aarch64-linux"
  ];
  imports = [
    ./modules/package.nix
    ./modules/development.nix
  ];
}
