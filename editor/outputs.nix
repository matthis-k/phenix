inputs@{ flake-parts, ... }:
flake-parts.lib.mkFlake { inherit inputs; } {
  # The agent is built for this system only.
  systems = [ "x86_64-linux" ];
  imports = [
    ./modules/outputs.nix
    ./modules/package.nix
    ./modules/checks.nix
    ./modules/mcp.nix
  ];
}
