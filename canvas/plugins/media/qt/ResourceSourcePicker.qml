pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../../frame-ui/qt" as FrameUi

ColumnLayout {
    id: picker
    objectName: "resourceSourcePicker"
    required property var chrome
    property bool busy: false
    property var choices: []
    signal back()
    signal browse()
    signal pick(var source)
    spacing: 12

    function refresh() { choices = chrome.inspectClipboard() }
    Component.onCompleted: refresh()
    Component.onDestruction: chrome?.releaseClipboard()

    RowLayout {
        Layout.fillWidth: true
        spacing: 4
        FrameUi.VectorAction {
            objectName: "resourceSourceBack"
            symbol: "left"
            iconColor: picker.chrome.secondaryText
            Accessible.name: qsTr("Back to Resources")
            onClicked: picker.back()
        }
        Label {
            text: qsTr("Add resource")
            font.pixelSize: 20
            font.weight: Font.DemiBold
            Layout.fillWidth: true
        }
    }

    CanvasScrollView {
        id: sourceScroll
        Layout.fillWidth: true
        Layout.fillHeight: true
        contentWidth: availableWidth
        ColumnLayout {
            width: sourceScroll.availableWidth
            spacing: 12
            SourceRow {
                objectName: "resourceBrowseFile"
                Layout.fillWidth: true
                text: qsTr("Choose a file…")
                detail: qsTr("Detects the format automatically")
                outlined: true
                onClicked: picker.browse()
            }
            SectionCard {
                Layout.fillWidth: true
                heading: qsTr("Clipboard")
                color: picker.chrome.sectionSurface
                ink: picker.chrome.text
                divider: picker.chrome.outline
                headerAction: ToolButton {
                    objectName: "resourceRefreshClipboard"
                    text: qsTr("Refresh")
                    implicitHeight: picker.chrome.touchTarget
                    enabled: !picker.busy
                    onClicked: picker.refresh()
                }

                Label {
                    Layout.fillWidth: true
                    Layout.leftMargin: 4
                    Layout.rightMargin: 4
                    Layout.bottomMargin: 4
                    text: picker.choices.length ? qsTr("Choose how to save what you copied.") :
                        qsTr("No supported clipboard content.")
                    color: picker.chrome.secondaryText
                    font.pixelSize: 12
                    wrapMode: Text.Wrap
                }
                Repeater {
                    model: picker.choices
                    delegate: SourceRow {
                        required property var modelData
                        objectName: "resourceClipboardChoice-" + (modelData.mime || modelData.kind)
                        Layout.fillWidth: true
                        text: qsTr("Add as %1").arg(modelData.label)
                        onClicked: picker.pick(modelData)
                    }
                }
            }
            Label {
                visible: picker.busy
                Layout.fillWidth: true
                text: qsTr("Adding resource…")
                color: picker.chrome.secondaryText
            }
        }
    }

    component SourceRow: ItemDelegate {
        id: control
        property string detail: ""
        property bool outlined: false
        implicitHeight: Math.max(picker.chrome.touchTarget, detail ? 64 : 48)
        padding: 12
        enabled: !picker.busy
        background: Rectangle {
            radius: 8
            border.width: control.visualFocus || control.outlined ? 1 : 0
            border.color: control.visualFocus ? picker.chrome.accent : picker.chrome.outline
            color: control.hovered || control.down || control.visualFocus
                ? picker.chrome.selected : picker.chrome.sectionRow
        }
        contentItem: ColumnLayout {
            spacing: 4
            Label {
                Layout.fillWidth: true
                text: control.text
                font.pixelSize: 14
                font.weight: Font.DemiBold
                color: control.enabled ? picker.chrome.text : picker.chrome.secondaryText
                elide: Text.ElideRight
            }
            Label {
                visible: control.detail.length > 0
                Layout.fillWidth: true
                text: control.detail
                color: picker.chrome.secondaryText
                font.pixelSize: 12
                elide: Text.ElideRight
            }
        }
    }
}
