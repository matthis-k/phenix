{ inputs, ... }:
{
  perSystem =
    { config, pkgs, ... }:
    let
      phenixQmlStyle = pkgs.kdePackages.callPackage ../package.nix { };
      phenixQtControlsStyle = pkgs.kdePackages.callPackage ../controls-package.nix {
        phenix-qml-style = phenixQmlStyle;
      };
      styleTest = pkgs.writeShellApplication {
        name = "phenix-qml-style-test";
        runtimeInputs = [
          pkgs.bash
          pkgs.coreutils
          pkgs.kdePackages.qtdeclarative
        ];
        text = ''
          export PHENIX_QML_IMPORT_PATH=${pkgs.kdePackages.qtdeclarative}/${pkgs.kdePackages.qtbase.qtQmlPrefix}
          export PHENIX_QTLIB_ROOT=${../.}
          exec bash ${../.}/tests/run-library-tests.sh
        '';
      };
      styleTests =
        pkgs.runCommand "phenix-qml-style-tests"
          {
            nativeBuildInputs = [
              pkgs.bash
              pkgs.coreutils
              pkgs.kdePackages.qtdeclarative
              pkgs.fontconfig
            ];
          }
          ''
            export PHENIX_QML_IMPORT_PATH=${pkgs.kdePackages.qtdeclarative}/${pkgs.kdePackages.qtbase.qtQmlPrefix}
            export PHENIX_QTLIB_ROOT=${pkgs.lib.cleanSource ../.}
            export FONTCONFIG_FILE=${pkgs.makeFontsConf { fontDirectories = [ pkgs.dejavu_fonts ]; }}
            mkdir -p "$out"
            bash ${pkgs.lib.cleanSource ../.}/tests/run-library-tests.sh > "$out/results.log"
            grep -E '^Totals:' "$out/results.log" > "$out/totals.log"
          '';
    in
    {
      packages = {
        inherit phenixQmlStyle phenixQtControlsStyle styleTest;
        phenix-qml-style = phenixQmlStyle;
        phenix-qt-controls-style = phenixQtControlsStyle;
        phenix-qml-style-test = styleTest;
        default = phenixQmlStyle;
      };

      checks = {
        phenix-qml-style = phenixQmlStyle;
        phenix-qt-controls-style = phenixQtControlsStyle;
        style-tests = styleTests;
      };

      apps = {
        phenix-qml-style-test = {
          type = "app";
          program = "${styleTest}/bin/phenix-qml-style-test";
        };
        phenix-qt-controls-preview = {
          type = "app";
          program = "${phenixQtControlsStyle}/bin/phenix-qt-controls-preview";
        };
      };
    };
}
