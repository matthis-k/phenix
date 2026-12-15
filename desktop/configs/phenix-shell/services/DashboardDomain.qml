import QtQuick

// A stable view model. Services still own observed state and perform actions.
QtObject {
    required property string role
    required property string label
    property string page: role
    property string pageTitle: label
    property string pageSubtitle: ""
    property string status: ""
    property string glyph: ""
    property string fallbackGlyph: "dialog-warning-symbolic"
    property color accent
    property bool marquee: false
}
