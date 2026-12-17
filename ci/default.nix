{ inputs, ... }:
let
  iso = import ./iso.nix { inherit inputs; };
  root = import ./root.nix { inherit inputs; };
in
{
  imports = map (module: builtins.removeAttrs module [ "flake" ]) [ iso root ];
  flake.lib = iso.flake.lib // root.flake.lib;
}
