inputs@{ flake-parts, ... }:
flake-parts.lib.mkFlake { inherit inputs; } {
  systems = [
    "x86_64-linux"
    "aarch64-linux"
  ];
  imports = [
    ./modules/wrappers/hyprland.nix
    ./modules/outputs.nix
    ./modules/package.nix
    ./modules/programs.nix
    ./modules/greeter.nix
    ./modules/shell-mcp.nix
    ./modules/development.nix
    ./modules/checks.nix
  ];
}
