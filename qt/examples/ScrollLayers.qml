import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Phenix.Hints
import Phenix.Style as Style

Flickable {
    id: view
    width: 410
    height: 325
    clip: true
    boundsBehavior: Flickable.StopAtBounds
    contentHeight: cards.height
    contentWidth: width
    readonly property alias delegates: repeated
    readonly property Style.Tones currentTones: Style.PhenixConfig.tones
    Style.CatppuccinTones { id: alternate; flavor: currentTones.dark ? "latte" : "mocha" }

    Column {
        id: cards
        width: view.width
        spacing: 8

        Repeater {
            id: repeated
            model: ["Network", "Audio", "System", "Bluetooth", "Battery", "Updates", "Session"]
            Style.Surface {
                id: card
                required property string modelData
                required property int index
                width: cards.width
                height: 108
                tones: index === 2 ? alternate : view.currentTones
                fillRole: "window"
                property int clicks: 0
                readonly property alias action: openButton
                readonly property alias inner: body

                Item {
                    anchors.fill: parent
                    anchors.margins: 4
                    Style.Surface {
                        id: body
                        anchors.fill: parent
                        inset: 4
                        fillRole: "card"

                        ColumnLayout {
                            anchors.fill: parent
                            anchors.margins: 8
                            Text {
                                text: card.modelData
                                color: body.foreground
                                font.bold: true
                                font.pixelSize: 16
                            }
                            RowLayout {
                                spacing: 0
                                PhenixHints.grouping: PhenixHints.Joined
                                Button { id: openButton; text: "Open"; onClicked: card.clicks++ }
                                Button { text: "Pin"; checkable: true }
                            }
                        }
                    }
                }
            }
        }
    }
}
