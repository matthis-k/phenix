{ lib }:
{
  mkDevProgram = import ./mk-dev-program.nix { inherit lib; };
  mkDevWrapper = import ./mk-dev-wrapper.nix { inherit lib; };
  mkStoreProgram = import ./mk-store-program.nix { inherit lib; };

  # Inputs whose dependency graph keeps its own nixpkgs. Consumers pass this to
  # the pin check as independentInputs. Add an entry only with a reason here.
  independentNixpkgs = [
    # Hyprland's binary cache is built against its own nixpkgs pin.
    "hyprland"
  ];
}
