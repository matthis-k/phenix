import QtQuick
import QtQuick.Layouts

ColumnLayout {
    id: root

    property var theme: PhenixConfig.controlTheme
    required property string layoutName
    required property string layoutVariant
    required property string formatsLocale
    property string interfaceLocale: ""

    spacing: theme.layout.gap("pair")

    Text {
        Layout.fillWidth: true
        text: root.layoutName
            ? qsTr("Keyboard: %1").arg(root.layoutName.toUpperCase() + (root.layoutVariant ? " (" + root.layoutVariant + ")" : ""))
            : qsTr("Keyboard layout unavailable")
        color: root.theme.subtext1
        font.pixelSize: 12
        wrapMode: Text.Wrap
    }

    Text {
        Layout.fillWidth: true
        text: qsTr("Date and time formats: %1").arg(root.formatsLocale)
        Accessible.name: root.interfaceLocale
            ? qsTr("%1. Interface language locale: %2.").arg(text).arg(root.interfaceLocale)
            : text
        color: root.theme.subtext1
        font.pixelSize: 12
        wrapMode: Text.Wrap
    }
}
