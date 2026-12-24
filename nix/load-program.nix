# Evaluate one program folder as if it were its own flake, with inputs chosen
# by the root flake. The folder is copied on its own, so a change in one folder
# never rebuilds another.
{ dir, inputs }:
let
  source = builtins.path {
    path = dir;
    name = "source";
  };
  # Names the folder's content, not the commit: an unrelated commit must not
  # change the revision that packages embed.
  rev = builtins.substring 11 32 (builtins.unsafeDiscardStringContext source);
  program = import "${source}/outputs.nix" (inputs // { self = program; }) // {
    inherit inputs rev;
    outPath = source;
  };
in
program
