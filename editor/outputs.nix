inputs@{ flake-parts, ... }:
flake-parts.lib.mkFlake { inherit inputs; } {
  systems = [
    "x86_64-linux"
    "aarch64-linux"
  ];
  imports = [
    ./modules/outputs.nix
    ./modules/package.nix
    ./modules/checks.nix
    ./modules/mcp.nix
  ];
}
