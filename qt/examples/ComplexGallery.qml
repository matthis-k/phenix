import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtQuick.Templates as T
import Phenix.Hints
import Phenix.Style as Style

Item {
    id: window
    width: 1100
    height: 680
    readonly property color color: Style.PhenixConfig.tones.backdrop
    property bool terminal: true
    property alias art: art
    property alias rings: rings
    property alias sidebar: sidebar
    property alias tabBar: tabBar
    property alias dockPane: dockPane
    property alias dockButtons: dockButtons
    property alias scopedSlider: scopedSlider
    property alias grid: grid
    property alias quietSpacing: quietSpacing
    property alias innerSpacing: innerSpacing
    property alias explicitSpacing: explicitSpacing

    readonly property Style.Tones currentTones: Style.PhenixConfig.tones
    Style.CatppuccinTones { id: localTones; flavor: currentTones.dark ? "latte" : "mocha" }

    component Label: Text {
        color: window.currentTones.text
        font.pixelSize: 15
        elide: Text.ElideRight
    }
    component Heading: Label { font.bold: true; font.pixelSize: 19 }

    Item {
        id: art
        anchors.fill: parent
        Rectangle { anchors.fill: parent; color: window.color }

        RowLayout {
            anchors.fill: parent
            anchors.margins: 24
            spacing: 16
            ColumnLayout {
                Layout.fillWidth: true
                Layout.fillHeight: true
                spacing: 16

                RowLayout {
                    Layout.fillWidth: true
                    Heading { Layout.fillWidth: true; text: "Phenix / mixed surfaces"; font.pixelSize: 24 }
                    T.AbstractButton {
                        id: status
                        objectName: "status"
                        text: "▸  Network"
                        checkable: true
                        checked: true
                        implicitHeight: 34
                        implicitWidth: 132
                        padding: 8

                        contentItem: Label {
                            text: status.text
                            horizontalAlignment: Text.AlignHCenter
                            verticalAlignment: Text.AlignVCenter
                            color: window.currentTones.resolveAccent("teal")
                            font.family: window.terminal ? "monospace" : "Sans Serif"
                        }
                        background: Rectangle {
                            id: strip
                            objectName: "statusBackground"
                            radius: window.terminal ? 0 : Style.PhenixConfig.baseRadius
                            color: window.currentTones.window
                            Rectangle {
                                objectName: "statusMarker"
                                anchors.bottom: parent.bottom
                                anchors.horizontalCenter: parent.horizontalCenter
                                width: window.terminal ? parent.width : 32
                                height: 3
                                radius: Math.min(strip.radius, height / 2)
                                color: window.currentTones.resolveAccent("teal")
                                visible: status.checked
                            }
                        }
                    }
                }

                RowLayout {
                    Layout.fillWidth: true
                    Layout.minimumHeight: 214
                    Layout.preferredHeight: 214
                    Layout.maximumHeight: 214
                    spacing: 12
                    ColumnLayout {
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        Layout.preferredWidth: 1
                        Heading { text: "Concentric layers" }
                        ContourLayers {
                            id: rings
                            Layout.fillWidth: true
                            Layout.fillHeight: true
                            radius: Style.PhenixConfig.baseRadius
                            Label {
                                anchors.centerIn: parent
                                text: [rings.topLeftRadius].concat(rings.layers.map(layer => layer.topLeftRadius)).join(" → ")
                            }
                        }
                    }
                    ColumnLayout {
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        Layout.preferredWidth: 1
                        Heading { text: "Independent branch" }
                        Style.Surface {
                            Layout.fillWidth: true
                            Layout.fillHeight: true
                            radius: Style.PhenixConfig.baseRadius
                            fillRole: "window"
                            Style.Surface { anchors.fill: parent; inset: 4; color: tones.groove }
                            // Controls intentionally not filling the parent have
                            // their own shape and still inherit its palette.
                            Button { text: "Independent control"; anchors.centerIn: parent; PhenixHints.accent: "blue" }
                        }
                    }
                }

                Style.Surface {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    Layout.minimumHeight: 315
                    contentInset: 16
                    Style.SpaceColumn {
                        id: quietSpacing
                        anchors.fill: parent
                        anchors.margins: parent.contentInset
                        Heading { text: "Responsive joined grid" }
                        GridLayout {
                            id: grid
                            Layout.fillWidth: true
                            columns: quietSpacing.width < 500 ? 3 : 6
                            Layout.preferredWidth: quietSpacing.width
                            Layout.maximumWidth: Infinity
                            columnSpacing: 0
                            rowSpacing: 0
                            uniformCellWidths: true
                            PhenixHints.grouping: PhenixHints.Joined

                            Repeater {
                                model: 18
                                Button {
                                    required property int index
                                    text: "Slot " + (index + 1)
                                    checkable: true
                                    Layout.fillWidth: true
                                }
                            }
                            function button(index) { return children.filter(child => child.phenixGroupMember)[index]; }
                        }
                        Style.SpaceColumn {
                            id: innerSpacing
                            Layout.fillWidth: true
                            Label { text: "Nested spacing and a deliberate override" }
                            Style.SpaceColumn {
                                id: explicitSpacing
                                spacing: 12
                                Label { text: "– Keep related controls together" }
                                Label { text: "– Preserve individual focus and selection" }
                            }
                        }
                        Item { Layout.fillHeight: true }
                    }
                }
            }

            Rectangle {
                id: sidebar
                Layout.preferredWidth: 330
                Layout.fillHeight: true
                color: window.currentTones.window
                // The docked sidebar window itself must remain square.
                radius: 0

                ColumnLayout {
                    anchors.fill: parent
                    anchors.margins: 16
                    spacing: 14
                    Heading { text: "Square sidebar" }
                    Label { text: "Joined tabs, attached pane, local palette" }
                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 0
                        TabBar {
                            id: tabBar
                            Layout.fillWidth: true
                            spacing: 0
                            background: null
                            Repeater {
                                model: ["Network", "Audio", "System"]
                                T.TabButton {
                                    id: tab
                                    required property int index
                                    required property string modelData
                                    text: modelData
                                    implicitHeight: 44
                                    implicitWidth: 95
                                    contentItem: Label {
                                        text: tab.text
                                        horizontalAlignment: Text.AlignHCenter
                                        verticalAlignment: Text.AlignVCenter
                                    }
                                    background: Style.Surface {
                                        color: tab.checked ? tones.control : tones.card
                                        topLeftRadius: tab.index === 0 ? radius : 0
                                        topRightRadius: tab.index === 2 ? radius : 0
                                        bottomLeftRadius: 0
                                        bottomRightRadius: 0
                                        Rectangle {
                                            anchors.horizontalCenter: parent.horizontalCenter
                                            anchors.bottom: parent.bottom
                                            anchors.bottomMargin: 4
                                            color: window.currentTones.resolveAccent("teal")
                                            width: 32
                                            height: 3
                                            radius: Math.min(Style.PhenixConfig.baseRadius, height / 2)
                                            visible: tab.checked
                                        }
                                    }
                                }
                            }
                        }
                        Style.Surface {
                            id: dockPane
                            Layout.fillWidth: true
                            implicitHeight: 160
                            contentInset: 12
                            topLeftRadius: 0
                            topRightRadius: 0
                            ColumnLayout {
                                anchors.fill: parent
                                anchors.margins: dockPane.contentInset
                                spacing: 8
                                Heading { text: tabBar.currentItem?.text ?? "Overview" }
                                RowLayout {
                                    id: dockButtons
                                    Layout.fillWidth: true
                                    spacing: 0
                                    PhenixHints.grouping: PhenixHints.Joined
                                    Button { objectName: "scan"; text: "Scan"; Layout.fillWidth: true }
                                    Button { text: "Connect"; Layout.fillWidth: true; PhenixHints.accent: "teal" }
                                    Button { text: "Details"; Layout.fillWidth: true }
                                }
                                Switch { text: "Show details"; checked: true }
                            }
                        }
                    }
                    Style.Surface {
                        id: localPanel
                        Layout.fillWidth: true
                        implicitHeight: 142
                        tones: localTones
                        contentInset: 12
                        ColumnLayout {
                            anchors.fill: parent
                            anchors.margins: localPanel.contentInset
                            Text { text: "Scoped alternate palette"; color: localTones.text; font.bold: true }
                            Slider { id: scopedSlider; Layout.fillWidth: true; value: 0.6; PhenixHints.accent: "mauve" }
                            Button { text: "Local mauve"; PhenixHints.accent: "mauve"; PhenixHints.radius: 0 }
                        }
                    }
                    Item { Layout.fillHeight: true }
                    Label { text: "One Qt style, different local rules."; opacity: 0.75 }
                }
            }
        }
    }
}
