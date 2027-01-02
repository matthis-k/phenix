import QtQuick

// A stable view model. Services still own observed state and perform actions.
QtObject {
    required property string role
    required property string label
    property string page: role
    property string pageTitle: label
    // The page in the launcher.
    property string pageGlyph: glyph
    property string searchLabel: pageTitle
    property string pageSubtitle: ""
    property string status: ""
    property string glyph: ""
    property string fallbackGlyph: "dialog-warning-symbolic"
    property color accent
    property bool marquee: false
    // How much it needs attention: 1 for a warning, 2 if critical. Colours the
    // overview and its icon in the bar.
    property int alert: 0
}
