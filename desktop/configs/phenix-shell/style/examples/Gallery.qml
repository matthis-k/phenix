import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Phenix.Hints
import Phenix.Style as Style

Window {
    id: gallery
    title: "Phenix Qt Quick Controls"
    visible: true
    width: 900
    height: 565
    color: Style.PhenixConfig.tones.backdrop
    property alias art: art
    readonly property Style.Tones tones: Style.PhenixConfig.tones

    component GalleryLabel: Text {
        color: gallery.tones.text
        font.pixelSize: Style.PhenixConfig.spacingUnit * 4
    }

    Item {
        id: art
        anchors.fill: parent
        Rectangle { anchors.fill: parent; color: gallery.color }
        ColumnLayout {
            anchors.fill: parent
            anchors.margins: 28
            spacing: 16
            GalleryLabel { text: "Phenix  /  Qt Quick Controls"; font.pixelSize: 28; font.bold: true }
            GalleryLabel { text: "Standard Qt controls • " + Style.PhenixConfig.flavor + " palette • " + Style.PhenixConfig.baseRadius + " px radius"; opacity: 0.75 }
            RowLayout {
                Layout.fillWidth: true
                Layout.fillHeight: true
                spacing: 16
                Style.Surface {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    Layout.preferredWidth: 414
                    contentInset: 16
                    ColumnLayout {
                        anchors.fill: parent
                        anchors.margins: parent.contentInset
                        spacing: 12
                        GalleryLabel { text: "Joined grid"; font.bold: true }
                        GalleryLabel { text: "Only the four outside corners are rounded."; opacity: 0.75 }
                        GridLayout {
                            Layout.fillWidth: true
                            columns: 3
                            rowSpacing: 0
                            columnSpacing: 0
                            uniformCellWidths: true
                            uniformCellHeights: true
                            PhenixHints.grouping: PhenixHints.Joined

                            Repeater {
                                model: ["Home", "Audio", "Display", "Network", "Nothing", "Storage", "Search", "Review", "Tools"]
                                Button {
                                    required property string modelData
                                    Layout.fillWidth: true
                                    Layout.preferredHeight: 52
                                    text: modelData === "Nothing" ? "Selected" : modelData
                                    checkable: true
                                    checked: modelData === "Nothing"
                                }
                            }
                        }
                        Item { Layout.fillHeight: true }
                        GalleryLabel { text: "Adjacent controls share one outline."; opacity: 0.75 }
                    }
                }
                Style.Surface {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    Layout.preferredWidth: 414
                    contentInset: 16
                    ColumnLayout {
                        anchors.fill: parent
                        anchors.margins: parent.contentInset
                        spacing: 12
                        GalleryLabel { text: "Defaults and accents"; font.bold: true }
                        GalleryLabel { text: "Plain controls follow the theme. Hints are optional."; opacity: 0.75 }
                        RowLayout {
                            Button { text: "Plain" }
                            Button { text: "Primary"; PhenixHints.accent: "primary" }
                            Button { text: "Mauve"; PhenixHints.accent: "mauve" }
                        }
                        GalleryLabel { text: "Volume"; }
                        Slider { Layout.fillWidth: true; value: 0.68; PhenixHints.accent: "teal" }
                        GalleryLabel { text: "Brightness"; }
                        Slider { Layout.fillWidth: true; value: 0.34 }
                        Switch { text: "Wi-Fi"; checked: true; PhenixHints.accent: "secondary" }
                        Switch { text: "Bluetooth" }
                        Item { Layout.fillHeight: true }
                        GalleryLabel { text: "The same palette also colors semantic surfaces."; opacity: 0.75 }
                    }
                }
            }
        }
    }
}
