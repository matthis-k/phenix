{
  stdenv,
  cmake,
  ninja,
  makeWrapper,
  qtbase,
  qtdeclarative,
  phenix-qml-style,
}:
stdenv.mkDerivation {
  pname = "phenix-qt-controls-style";
  version = "0.1.0";
  src = ./.;
  dontWrapQtApps = true;
  cmakeDir = "../native";
  nativeBuildInputs = [
    cmake
    ninja
    makeWrapper
  ];
  buildInputs = [
    qtbase
    qtdeclarative
  ];
  cmakeFlags = [ "-DQML_INSTALL_DIR=${qtbase.qtQmlPrefix}" ];
  postInstall = ''
    for source in "$src"/Phenix/*; do
      if [ "$(basename "$source")" != Style ] && [ "$(basename "$source")" != Ui ]; then
        cp -R "$source" "$out/${qtbase.qtQmlPrefix}/Phenix/"
      fi
    done
    for module in Style Ui; do
      ln -s "${phenix-qml-style}/${qtbase.qtQmlPrefix}/Phenix/$module" "$out/${qtbase.qtQmlPrefix}/Phenix/$module"
    done
    install -Dm644 "$src/examples/Gallery.qml" "$out/share/phenix-qt-controls-style/Gallery.qml"
    makeWrapper ${qtdeclarative}/bin/qml "$out/bin/phenix-qt-controls-preview" \
      --prefix QML_IMPORT_PATH : "$out/${qtbase.qtQmlPrefix}:${qtdeclarative}/${qtbase.qtQmlPrefix}" \
      --set QT_QUICK_CONTROLS_STYLE Phenix \
      --set QT_QUICK_CONTROLS_FALLBACK_STYLE Basic \
      --add-flags "$out/share/phenix-qt-controls-style/Gallery.qml"
  '';
}
