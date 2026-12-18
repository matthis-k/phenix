pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtQuick.Shapes
import "../../frame-ui/qt" as FrameUi
import "../../frame-ui/qt/FrameGlyphs.js" as Icons

ColumnLayout {
    id: library
    required property var runtime
    required property var chrome
    property bool placing: false
    property bool anchored: false
    property bool adding: false
    signal closeRequested()
    signal browseFile()
    signal place(var entry)
    property var rows: []
    readonly property string query: search.text.trim().toLocaleLowerCase()
    readonly property var available: placing ? rows.filter(library.canPlace) : rows
    readonly property var matches: available.filter(row => !query ||
        [row.name, row.mime, row.url, kind(row)].some(value => value.toLocaleLowerCase().includes(query)))
    spacing: 8

    function kind(row) {
        if (row.url) return qsTr("Link")
        const format=chrome.resourceFormat(row.mime)
        if(format)return format.label
        if (row.mime === "application/pdf") return qsTr("PDF")
        if (row.mime.startsWith("image/")) return qsTr("Image")
        if (row.mime.startsWith("video/")) return qsTr("Video")
        if (row.mime.startsWith("audio/")||row.mime==="application/ogg") return qsTr("Audio")
        return qsTr("File")
    }
    function canPlace(row) {
        return row.url ? !!runtime.clipboardLinkKind(row.url) :
            !!chrome.resourceFormat(row.mime) || !!runtime.clipboardFileKind(row.mime) ||
            row.mime === "application/ogg"
    }

    function refresh() { if (visible) rows = runtime.resources() }
    onVisibleChanged: refresh()
    Component.onCompleted: refresh()
    Connections {
        target: library.runtime
        function onResourcesChanged() {
            if(library.adding){library.adding=false;search.clear()}
            library.refresh()
        }
    }

    ColumnLayout {
        visible: !library.adding
        Layout.fillWidth: true
        Layout.fillHeight: true
        spacing: 12
        RowLayout {
            visible: library.placing
            Layout.fillWidth: true
            spacing: 8
            ColumnLayout {
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                spacing: 4
                Label {
                    objectName: "resourcePlacementTitle"
                    Layout.fillWidth: true
                    text: library.anchored ? qsTr("Place a resource here") : qsTr("Place a resource")
                    font.pixelSize: 20
                    font.weight: Font.DemiBold
                    wrapMode: Text.Wrap
                }
                Label {
                    objectName: "resourcePlacementHint"
                    Layout.fillWidth: true
                    text: library.anchored ? qsTr("Choose an item to insert at the spot you tapped.") :
                        qsTr("Choose an item, then tap the canvas to place it.")
                    color: library.chrome.secondaryText
                    font.pixelSize: 12
                    wrapMode: Text.Wrap
                }
            }
            FrameUi.VectorAction {
                objectName: "resourcePlacementClose"
                symbol: "close"
                Layout.minimumWidth: library.chrome.touchTarget
                Layout.minimumHeight: library.chrome.touchTarget
                iconColor: library.chrome.secondaryText
                Accessible.name: qsTr("Close resource picker")
                onClicked: library.closeRequested()
            }
        }
        TextField {
            id: search
            objectName: "resourceSearch"
            Layout.fillWidth: true
            implicitHeight: library.chrome.touchTarget
            placeholderText: qsTr("Search resources")
            placeholderTextColor: library.chrome.secondaryText
            color: library.chrome.text
            Accessible.name: placeholderText
            maximumLength: 256
            leftPadding: 36
            rightPadding: clearSearch.visible ? library.chrome.touchTarget : 12
            verticalAlignment: TextInput.AlignVCenter
            background: Rectangle {
                radius: 8
                color: library.chrome.container
                border.width: 1
                border.color: search.activeFocus ? library.chrome.accent : library.chrome.outline
            }
            ResourceGlyph {
                symbol: "search"
                color: library.chrome.secondaryText
                x: 8
                width: implicitWidth
                height: implicitHeight
                anchors.verticalCenter: parent.verticalCenter
            }
            FrameUi.VectorAction {
                id: clearSearch
                objectName: "resourceClearSearch"
                visible: search.text.length > 0
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                width: library.chrome.touchTarget
                height: width
                symbol: "close"
                glyphSize: 18
                iconColor: library.chrome.secondaryText
                Accessible.name: qsTr("Clear resource search")
                onClicked: { search.clear(); search.forceActiveFocus() }
            }
        }
        Label {
            visible: library.runtime.resourceBusy || library.matches.length === 0
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            color: library.chrome.secondaryText
            text: library.runtime.resourceBusy ? qsTr("Preparing resource…") :
                library.query ? qsTr("No matching resources.") :
                library.placing ? qsTr("No placeable resources. Add one in Notebook → Resources, or insert a file directly on the canvas.") :
                qsTr("No saved resources yet. Use + to add a file or save from the clipboard.")
        }

        SectionCard {
            visible: library.matches.length > 0
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.maximumHeight: implicitHeight
            heading: library.query ? qsTr("Matches") : qsTr("Saved resources")
            color: library.chrome.sectionSurface
            ink: library.chrome.text
            divider: library.chrome.outline
            headerAction: Label {
                text: String(library.matches.length)
                font.pixelSize: 12
                color: library.chrome.secondaryText
            }

            CanvasListView {
                id: list
                objectName: "resourceList"
                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.minimumHeight: 0
                implicitHeight: list.count ? list.count * (rowHeight + spacing) - spacing : 0
                clip: true
                model: library.matches
                spacing: 4
                readonly property real rowHeight: Math.max(library.chrome.touchTarget, 56)
                ScrollBar.vertical: ScrollBar { id: scrollbar }
                delegate: Rectangle {
                    id: row
                    required property var modelData
                    width: Math.max(0, list.width - (scrollbar.size < 1 ? 12 : 0))
                    implicitHeight: list.rowHeight
                    height: implicitHeight
                    radius: 8
                    color: resourceRow.hovered || resourceRow.down || resourceRow.visualFocus
                        ? library.chrome.selected : library.chrome.sectionRow
                    RowLayout {
                        anchors.fill: parent
                        spacing: 0
                        ItemDelegate {
                            id: resourceRow
                            objectName: "resourceRow-" + row.modelData.id
                            Layout.fillWidth: true
                            Layout.minimumWidth: 0
                            Layout.fillHeight: true
                            leftPadding: 12
                            rightPadding: 8
                            background: null
                            enabled: !library.runtime.resourceBusy && (row.canPlace || (!library.placing && !!row.modelData.url))
                            Accessible.name: row.modelData.name
                            Accessible.description: !row.canPlace ? qsTr("Open link") :
                                library.anchored ? qsTr("Place at the tapped spot") : qsTr("Place on canvas")
                            onClicked: {
                                if (row.canPlace) library.place(row.modelData)
                                else if(row.modelData.url) library.runtime.openResourceLink(row.modelData.url)
                            }
                            contentItem: RowLayout {
                                spacing: 8
                                ColumnLayout {
                                    Layout.fillWidth: true
                                    Layout.minimumWidth: 0
                                    spacing: 2
                                    Label {
                                        Layout.fillWidth: true
                                        text: row.modelData.name
                                        font.pixelSize: 14
                                        font.weight: Font.DemiBold
                                        textFormat: Text.PlainText
                                        elide: Text.ElideRight
                                    }
                                    Label {
                                        Layout.fillWidth: true
                                        text: library.kind(row.modelData) + (row.modelData.url ? " · " + row.modelData.url :
                                            " · " + qsTr("%1 KiB").arg(Math.ceil(row.modelData.size / 1024)))
                                        textFormat: Text.PlainText
                                        color: library.chrome.secondaryText
                                        font.pixelSize: 12
                                        elide: Text.ElideRight
                                    }
                                }
                                ResourceGlyph {
                                    visible: library.placing
                                    symbol: "right"
                                    color: library.chrome.secondaryText
                                }
                            }
                        }
                        FrameUi.VectorAction {
                            visible: !library.placing
                            enabled: !library.runtime.resourceBusy
                            symbol: "close"
                            Layout.preferredWidth: library.chrome.touchTarget
                            Layout.fillHeight: true
                            glyphSize: 18
                            iconColor: library.chrome.secondaryText
                            Accessible.name: qsTr("Remove resource")
                            onClicked: {
                                const id = row.modelData.id
                                library.chrome.requestAction(qsTr("Remove resource"), null,
                                    qsTr("Remove this source from Resources? Existing placements will stay."),
                                    () => ({ok:library.runtime.removeResource(id),error:qsTr("Could not remove the resource.")}))
                            }
                        }
                    }
                    readonly property bool canPlace: library.placing || library.canPlace(modelData)
                }
            }
        }
        Item { Layout.fillHeight: true }
        Rectangle {
            visible: !library.placing
            Layout.fillWidth: true
            implicitHeight: 1
            color: library.chrome.outline
        }
        FrameUi.VectorAction {
            id: addButton
            objectName: "resourceAdd"
            visible: !library.placing
            Layout.alignment: Qt.AlignRight
            Layout.minimumWidth: library.chrome.touchTarget
            Layout.minimumHeight: library.chrome.touchTarget
            symbol: "add"
            iconColor: library.chrome.accentInk
            glyphSize: 24
            background: Rectangle {
                objectName: "resourceAddFill"
                anchors.centerIn: parent
                width: library.chrome.touchTarget
                height: width
                radius: width / 2
                color: addButton.down ? Qt.darker(library.chrome.accentFill, 1.07) :
                    addButton.hovered ? Qt.lighter(library.chrome.accentFill, 1.08) : library.chrome.accentFill
                opacity: addButton.enabled ? 1 : 0.38
                border.width: addButton.visualFocus ? 2 : 0
                border.color: library.chrome.accentInk
            }
            Accessible.name: qsTr("Add resource")
            enabled: !library.runtime.resourceBusy
            onClicked: library.adding=true
        }
    }
    Loader {
        active: library.adding
        visible: active
        Layout.fillWidth: true
        Layout.fillHeight: true
        sourceComponent: ResourceSourcePicker {
            chrome: library.chrome
            busy: library.runtime.resourceBusy
            onBack: library.adding=false
            onBrowse: library.browseFile()
            onPick: source => library.runtime.addResourceSource(source)
        }
    }

    component ResourceGlyph: Shape {
        id: glyph
        required property string symbol
        required property color color
        implicitWidth: 24
        implicitHeight: 24
        preferredRendererType: Shape.CurveRenderer
        ShapePath {
            strokeColor: glyph.color
            strokeWidth: 1.6
            fillColor: "transparent"
            capStyle: ShapePath.RoundCap
            PathSvg { path: Icons.path(glyph.symbol) }
        }
    }
}
