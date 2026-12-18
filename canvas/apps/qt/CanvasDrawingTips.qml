import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

// The same live touch-mode explanation appears on first use and in Settings.
ColumnLayout {
    id: tips
    required property var theme
    required property bool fingerDrawing
    property bool compact: false
    property bool pageSwipe: false
    property bool toolPopup: false
    signal toggleDrawing()
    spacing: 16

    component Tip: RowLayout {
        required property string icon
        required property string title
        required property string detail
        property bool hand: false
        id: row
        Layout.fillWidth: true
        spacing: 10
        CanvasToolIcon {
            theme: tips.theme
            svg: row.icon
            visible: !row.hand
            ink: tips.theme.uiPrimary
            Layout.preferredWidth: tips.theme.touchTarget
            Layout.alignment: Qt.AlignTop
            Accessible.ignored: true
        }
        ToolButton {
            objectName: row.hand ? (tips.compact ? "startFingerDrawing" : "tipsFingerDrawing") : ""
            visible: row.hand
            Layout.preferredWidth: tips.theme.touchTarget
            Layout.preferredHeight: tips.theme.touchTarget
            Layout.alignment: Qt.AlignVCenter
            Accessible.name: tips.fingerDrawing ? qsTr("Turn off finger drawing") : qsTr("Turn on finger drawing")
            onClicked: tips.toggleDrawing()
            background: Rectangle {
                radius: 12
                color: parent.down ? tips.theme.uiContainer : tips.theme.uiSelected
                border.color: tips.theme.uiFocus
                border.width: parent.activeFocus ? 2 : 1
            }
            contentItem: CanvasToolIcon {
                theme: tips.theme
                svg: row.icon
                ink: tips.theme.uiPrimary
            }
        }
        ColumnLayout {
            Layout.fillWidth: true
            spacing: 3
            Label {
                Layout.fillWidth: true
                text: row.title
                font.pixelSize: 14
                font.weight: Font.DemiBold
                wrapMode: Text.WordWrap
                color: tips.theme.uiOnSurface
                Accessible.role: Accessible.Heading
            }
            Label {
                Layout.fillWidth: true
                text: row.detail
                font.pixelSize: 13
                wrapMode: Text.WordWrap
                color: tips.theme.uiOnSurfaceVariant
            }
        }
    }

    Tip {
        hand: true
        icon: tips.theme.glyphs.panHand
        title: tips.fingerDrawing ? qsTr("Finger drawing is on")
            : Qt.platform.os === "android" ? qsTr("Draw with a pen") : qsTr("Draw with a pen or mouse")
        detail: tips.fingerDrawing
            ? qsTr("Pan with two fingers. Tap the hand to turn off finger drawing.")
            : tips.compact ? qsTr("One finger pans. Tap the hand for finger drawing.")
            : qsTr("With a brush selected, one finger pans. Tap the hand to draw with a finger.")
    }
    Tip {
        visible: !tips.compact
        icon: tips.theme.glyphs.adjustments
        title: qsTr("Tool settings")
        detail: qsTr("Tap a tool group to see its tools. Hold a tool for quick settings. Tap or drag the sidebar edge to show more.")
    }
    Tip {
        visible: !tips.compact
        icon: tips.theme.glyphs.undo
        title: qsTr("Undo and redo")
        detail: qsTr("By default, tap once with two fingers to undo or three to redo. Change these shortcuts in Input bindings.")
    }
    Tip {
        visible: !tips.compact && tips.toolPopup
        icon: tips.theme.glyphs.allTools
        title: qsTr("Pen shortcuts")
        detail: qsTr("Hover over the page and click the pen side button to open the tool menu. You can also press E while hovering.")
    }
    Tip {
        visible: !tips.compact
        icon: tips.theme.glyphs.notebook
        title: qsTr("Change pages")
        detail: tips.pageSwipe
            ? qsTr("Swipe left with three fingers for the next page or right for the previous one. Notebook lists all pages.")
            : qsTr("Open Notebook to choose a page. Three-finger page swipes are off.")
    }
}
