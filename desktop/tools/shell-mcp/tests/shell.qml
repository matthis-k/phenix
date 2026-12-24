// A shell with one of everything the server has to handle.
import QtQuick
import QtQuick.Controls.Basic
import Quickshell

ShellRoot {
    PanelWindow {
        id: panel
        // Away from the corner, so that a wrong origin shows.
        anchors { left: true; bottom: true }
        margins { left: 100; bottom: 50 }
        implicitWidth: 400
        implicitHeight: 300
        focusable: true

        Column {
            Button {
                property int count: 0
                text: "Pressed " + count
                Accessible.name: text
                Accessible.description: hovered ? "hovered" : ""
                onClicked: count += 1
                TapHandler {
                    acceptedButtons: Qt.RightButton
                    onTapped: menu.visible = true
                }
            }
            Slider {
                id: slider
                Accessible.name: "Level"
                width: 200
                to: 100
            }
            TextField {
                id: field
                property string chord: "none"
                Accessible.name: "Field"
                Accessible.description: "chord " + chord
                Keys.onPressed: event => {
                    if (event.key === Qt.Key_K && event.modifiers === (Qt.ControlModifier | Qt.ShiftModifier))
                        chord = "ctrl+shift+k";
                }
            }
            ListView {
                width: 200
                height: 60
                clip: true
                model: 20
                cacheBuffer: 1000
                delegate: Button {
                    required property int index
                    width: 200
                    height: 30
                    text: "Row " + index
                    Accessible.name: text
                }
            }
        }

        PopupWindow {
            id: menu
            anchor.window: panel
            anchor.rect.x: 250
            anchor.rect.y: 20
            implicitWidth: 120
            implicitHeight: 40
            Button {
                anchors.fill: parent
                text: "Menu entry"
                Accessible.name: text
                onClicked: { menu.visible = false; slider.value = 7; }
            }
        }
    }
}
