# A password dialog for the oo7 keyring, in place of KDE's or GNOME's own.
{
  stdenv,
  cmake,
  ninja,
  qtbase,
  qtdeclarative,
  qtwayland,
  wrapQtAppsHook,
  phenix-qml-style,
}:
stdenv.mkDerivation {
  pname = "phenix-secret-prompt";
  version = "1.0";
  src = ./.;
  nativeBuildInputs = [
    cmake
    ninja
    wrapQtAppsHook
  ];
  buildInputs = [
    qtbase
    qtdeclarative
    qtwayland
  ];
  qtWrapperArgs = [
    "--prefix QML_IMPORT_PATH : ${phenix-qml-style}/${qtbase.qtQmlPrefix}"
  ];
  # Started by the bus: by systemd where the unit is installed, else directly.
  postInstall = ''
    mkdir -p "$out/share/dbus-1/services"
    cat > "$out/share/dbus-1/services/org.kde.secretprompter.service" <<EOF
    [D-BUS Service]
    Name=org.kde.secretprompter
    Exec=$out/libexec/phenix-secret-prompt
    SystemdService=phenix-secret-prompt.service
    EOF
  '';
  meta.mainProgram = "phenix-secret-prompt";
}
