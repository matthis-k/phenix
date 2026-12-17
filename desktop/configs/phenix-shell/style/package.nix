{ stdenvNoCC, qtbase }:
stdenvNoCC.mkDerivation {
  pname = "phenix-qml-style";
  version = "0.4.0";
  src = ./.;
  dontBuild = true;
  dontConfigure = true;
  installPhase = ''
    runHook preInstall
    mkdir -p "$out/${qtbase.qtQmlPrefix}/Phenix"
    cp -R Phenix/Style Phenix/Ui "$out/${qtbase.qtQmlPrefix}/Phenix/"
    runHook postInstall
  '';
}
