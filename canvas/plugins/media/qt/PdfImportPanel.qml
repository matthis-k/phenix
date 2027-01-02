import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Phenix.Canvas
import Phenix.Style as Style

// Where the pages of a PDF go, and which of them.
ColumnLayout {
    id: panel
    objectName: "pdfImportOptions"
    required property var runtime
    required property var services
    required property var chrome
    required property url source
    signal finished()
    spacing: 9
    RowLayout {
        Layout.fillWidth: true
        Label { text: qsTr("Import PDF"); font.pixelSize: 22; Layout.fillWidth: true }
        VectorAction { symbol: "close"; iconColor: panel.chrome.text; Accessible.name: qsTr("Cancel import"); onClicked: panel.finished() }
    }
    Label { text: qsTr("Destination"); Layout.fillWidth: true }
    Style.ChoiceGroup {
        id: destination
        objectName: "pdfImportDestination"
        tones: panel.chrome.tones
        touchTarget: panel.chrome.touchTarget
        currentIndex: 0
        onActivated: index => currentIndex = index
        Layout.fillWidth: true
        Accessible.name: qsTr("PDF import destination")
        model: [qsTr("New notebook"), qsTr("After current page")]
    }
    Label { text: qsTr("Layout"); Layout.fillWidth: true }
    Style.ChoiceGroup {
        id: layout
        objectName: "pdfImportLayout"
        tones: panel.chrome.tones
        touchTarget: panel.chrome.touchTarget
        currentIndex: 0
        onActivated: index => currentIndex = index
        Layout.fillWidth: true
        Accessible.name: qsTr("PDF layout")
        model: [qsTr("One notebook page per PDF page"), qsTr("Grid on an infinite canvas")]
    }
    Label {
        Layout.fillWidth: true
        wrapMode: Text.WordWrap
        color: panel.chrome.secondaryText
        text: layout.currentIndex === 0
            ? qsTr("Keeps each PDF page at its original size.")
            : qsTr("Places the chosen pages together as locked backgrounds on one infinite page.")
    }
    RowLayout {
        visible: layout.currentIndex === 1
        Layout.fillWidth: true
        Label { text: qsTr("Columns"); Layout.fillWidth: true }
        SpinBox { id: columns; objectName: "pdfImportColumns"; from: 1; to: 6; value: 3; Accessible.name: qsTr("Grid columns") }
    }
    Label { text: qsTr("Pages"); Layout.fillWidth: true }
    Style.ChoiceGroup {
        id: scope
        objectName: "pdfImportPageScope"
        tones: panel.chrome.tones
        touchTarget: panel.chrome.touchTarget
        currentIndex: 0
        onActivated: index => currentIndex = index
        Layout.fillWidth: true
        Accessible.name: qsTr("Pages to import")
        model: [qsTr("All pages"), qsTr("Page or range")]
    }
    TextField {
        id: range
        objectName: "pdfImportPageRange"
        Layout.fillWidth: true
        visible: scope.currentIndex === 1
        placeholderText: qsTr("For example, 4 or 2–8")
        Accessible.name: qsTr("Page number or range")
        validator: RegularExpressionValidator { regularExpression: /[1-9][0-9]*(\s*[-–]\s*[1-9][0-9]*)?/ }
    }
    Item { Layout.fillHeight: true }
    Button {
        objectName: "confirmPdfImportButton"
        Layout.alignment: Qt.AlignRight
        implicitHeight: panel.chrome.touchTarget
        text: qsTr("Import PDF")
        highlighted: true
        enabled: !panel.services.fileImportBusy && (scope.currentIndex === 0 || range.acceptableInput)
        onClicked: if (panel.runtime.importPdf(panel.source, layout.currentIndex === 1,
                           scope.currentIndex === 1 ? range.text : "", columns.value, destination.currentIndex === 1))
            panel.finished()
    }
}
