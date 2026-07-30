{ lib }:
{
  mkDevProgram = import ./mk-dev-program.nix { inherit lib; };
  mkDevWrapper = import ./mk-dev-wrapper.nix { inherit lib; };
  mkStoreProgram = import ./mk-store-program.nix { inherit lib; };
}
