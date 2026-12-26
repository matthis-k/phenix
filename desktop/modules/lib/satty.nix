# Satty with its settings.
{ pkgs }:
let
  settings = pkgs.writeText "satty-config.toml" ''
    [general]
    copy-command = "${pkgs.wl-clipboard}/bin/wl-copy"
    corner-roundness = 10
    early-exit = true
    fullscreen = true
    initial-tool = "arrow"
    actions-on-enter = ["save-to-clipboard", "save-to-file", "exit"]
    actions-on-escape = ["exit"]
    actions-on-right-click = ["save-to-clipboard", "save-to-file", "exit"]
  '';
in
pkgs.symlinkJoin {
  name = "satty";
  paths = [ pkgs.satty ];
  nativeBuildInputs = [ pkgs.makeWrapper ];
  postBuild = ''
    wrapProgram "$out/bin/satty" --add-flags "--config ${settings}"
  '';
  meta.mainProgram = "satty";
}
