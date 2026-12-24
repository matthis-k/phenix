# Checks a program's plugin list and returns its parts by plugin ID.
#
# A plugin is `{ id; requires ? [ ]; parts; }`, where `parts` maps a program to
# what that program loads. A plugin without a part for this program still
# counts as listed. The list's order has no meaning.
{ lib }:
program: list:
let
  fail = message: throw "${program} plugins: ${message}";
  known = [
    "id"
    "requires"
    "parts"
  ];
  ids = map (plugin: plugin.id or (fail "a plugin has no id")) list;
  repeated = lib.unique (lib.filter (id: lib.count (other: other == id) ids > 1) ids);
  check =
    plugin:
    let
      unknown = lib.attrNames (removeAttrs plugin known);
      missing = lib.subtractLists ids (plugin.requires or [ ]);
    in
    if unknown != [ ] then
      fail "${plugin.id} has unknown fields: ${toString unknown}"
    else if missing != [ ] then
      fail "${plugin.id} requires ${lib.concatStringsSep ", " missing}, which the list lacks"
    else
      lib.optional (plugin ? parts.${program}) {
        name = plugin.id;
        value = plugin.parts.${program} // {
          requires = plugin.requires or [ ];
        };
      };
  parts = lib.concatMap check list;
in
if repeated != [ ] then
  fail "listed more than once: ${lib.concatStringsSep ", " repeated}"
else
  lib.listToAttrs parts
