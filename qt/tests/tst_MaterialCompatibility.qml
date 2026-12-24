import QtQuick
import QtQuick.Controls
import QtTest
import Phenix.Hints

Item {
    Button { id: control; text: "Still Material"; PhenixHints.accent: "mauve" }
    TestCase {
        name: "OtherStyle"
        function test_hintsAreIndependentOfSelectedStyle() {
            compare(control.PhenixHints.accent, "mauve");
            compare(control.phenixGroupMember, undefined);
            verify(control.background !== null);
        }
    }
}
