# The package that provides a command, or why there is no single one.
# `candidates` are the attributes whose package contains it.
{
  nixpkgs,
  command,
  candidates,
  system ? builtins.currentSystem,
}:
let
  pkgs = import nixpkgs { inherit system; };
  inherit (pkgs) lib;
  # Names that differ from the package most people mean.
  usual = {
    convert = "imagemagick";
    java = "jdk";
    javac = "jdk";
    nc = "netcat";
    node = "nodejs";
    npm = "nodejs";
    npx = "nodejs";
    pip = "python3Packages.pip";
    psql = "postgresql";
    python = "python3";
    xxd = "unixtools.xxd";
  };
  package = name: lib.attrByPath (lib.splitString "." name) null pkgs;
  # Also leaves out what is broken, unfree or only for other systems.
  works =
    name: (builtins.tryEval (lib.isDerivation (package name) && (package name).drvPath != "")).value;
  top = lib.filter (name: !lib.hasInfix "." name && works name) candidates;
  main = lib.filter (name: (package name).meta.mainProgram or null == command) top;
  # `imagemagick`, not `imagemagick_light` or `imagemagickBig`.
  common = lib.filter (name: lib.all (lib.hasPrefix name) main) main;
  named = lib.filter works (lib.optional (usual ? ${command}) usual.${command} ++ [ command ]);
  choice =
    if named != [ ] then
      lib.head named
    else if common != [ ] then
      lib.head common
    else if lib.length top == 1 then
      lib.head top
    else
      null;
in
{
  inherit choice;
  several = lib.take 12 top;
  build = lib.getBin (package choice);
}
