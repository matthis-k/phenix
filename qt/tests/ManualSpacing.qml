import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Phenix.Style as Style

Style.Surface {
    id: card
    property string heading: "Audio"
    readonly property Style.Tones theme: Style.PhenixConfig.tones
    contentInset: 16
    implicitWidth: 342
    implicitHeight: body.implicitHeight + contentInset * 2

    component Label: Text {
        color: card.theme.text
        font.pixelSize: 15
    }

    ColumnLayout {
        id: body
        width: card.width - card.contentInset * 2
        x: card.contentInset
        y: card.contentInset
        spacing: 16
        Label { text: card.heading; font.pixelSize: 22; font.bold: true }
        ColumnLayout {
            spacing: 8
            Layout.fillWidth: true
            Label { text: "Output"; font.bold: true }
            ColumnLayout {
                spacing: 4
                Layout.fillWidth: true
                Label { text: "Speakers"; opacity: 0.75 }
                Slider { Layout.fillWidth: true; value: 0.65 }
            }
            Switch { text: "Mute" }
        }
        ColumnLayout {
            spacing: 8
            Layout.fillWidth: true
            Label { text: "Input"; font.bold: true }
            ColumnLayout {
                spacing: 4
                Layout.fillWidth: true
                Label { text: "Microphone"; opacity: 0.75 }
                Slider { Layout.fillWidth: true; value: 0.48 }
            }
        }
    }
}
