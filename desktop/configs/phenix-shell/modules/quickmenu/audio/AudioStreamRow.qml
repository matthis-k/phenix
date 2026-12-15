import QtQuick
import QtQuick.Layouts
import QtQuick.Controls.Basic

import qs.services
import qs.components

InsetCard {
    id: root
    objectName: "audioStream:" + stream.id

    required property var stream
    property var routes: []
    property int contentWidth: 360
    property int itemSpacing: Config.spacing.itemStack
    property int actionHeight: 28
    property int iconSlotWidth: 28
    property int iconSize: 20
    property int itemIconSize: 22
    property int itemTextSize: 14
    property int itemSubtextSize: 12
    property int iconTextGap: 10
    property int horizontalPadding: contentInset
    property int verticalPadding: Config.spacing.rowInset
    property int sliderHeight: 24
    property int sliderWidth: 100
    property bool forcedDetailed: false
    property bool localDetailed: false

    readonly property bool detailed: root.forcedDetailed || root.localDetailed
    readonly property bool canSelectOutput: root.routes.length > 1

    property var observedRouteId: ""
    signal outputRequested(var outputId)
    signal muteRequested
    signal volumeRequested(real value)

    signal toggleDetailsRequested

    implicitWidth: root.contentWidth
    implicitHeight: rowContent.implicitHeight + root.verticalPadding * 2

    SemanticColumn {
        id: rowContent
        anchors.fill: parent
        anchors.topMargin: root.verticalPadding
        anchors.bottomMargin: root.verticalPadding
        group: SemanticColumn.Compact

        SemanticRow {
            Layout.fillWidth: true
            group: SemanticRow.LabelAndAction

            Icon {
                Layout.preferredWidth: root.itemIconSize
                Layout.preferredHeight: root.itemIconSize
                useBuiltInGlyph: false
                iconName: root.stream.iconName
                fallbackIconName: "audio-x-generic-symbolic"
                color: root.stream.iconColor
                implicitSize: root.itemIconSize
            }

            SemanticColumn {
                Layout.fillWidth: true
                group: SemanticColumn.TextPair

                MarqueeLabel {
                    Layout.fillWidth: true
                    Layout.minimumWidth: 0
                    hoverTarget: root
                    motionEnabled: Config.behaviour.animation.enabled
                    text: root.stream.name
                    color: Config.styling.text0
                    font.pixelSize: root.itemTextSize
                    font.bold: true
                }

                Text {
                    Layout.fillWidth: true
                    text: root.stream.defaultTarget ? qsTr("Default output") : (root.stream.targetName || qsTr("No output"))
                    color: Config.styling.text2
                    font.pixelSize: root.itemSubtextSize
                    elide: Text.ElideRight
                }
            }

            SemanticLabel {
                visible: root.stream.muted
                role: SemanticLabel.Supporting
                text: qsTr("Muted")
                color: root.stream.iconColor
            }

            DashboardDetailToggle {
                id: routeToggle
                available: root.canSelectOutput
                detailed: root.detailed
                forcedDetailed: root.forcedDetailed
                localDetailed: root.localDetailed
                subject: root.stream.name
                onToggleRequested: root.toggleDetailsRequested()
            }
        }

        VolumeSliderRow {
            Layout.fillWidth: true
            entry: root.stream
            onMuteRequested: root.muteRequested()
            onVolumeRequested: value => root.volumeRequested(value)
            sliderHeight: root.sliderHeight
            sliderWidth: root.sliderWidth
            iconSlotWidth: root.iconSlotWidth
            iconTextGap: root.iconTextGap
            iconSize: root.iconSize
        }

        Expander {
            id: routeBody
            Layout.fillWidth: true
            // Let the gap close with the route, rather than disappear on the last frame.
            Layout.topMargin: -rowContent.spacing * (1 - progress)
            expanded: root.detailed && root.canSelectOutput
            restoreFocusTo: routeToggle
            onExpandedChanged: {
                if (!expanded && outputSelector.popup.visible)
                    outputSelector.popup.close();
            }

            RowLayout {
                width: parent.width
                height: implicitHeight
                spacing: root.itemSpacing

                SemanticLabel {
                    role: SemanticLabel.Supporting
                    text: qsTr("Output")
                }

                PlainComboBox {
                    id: outputSelector
                    objectName: "streamOutputSelector"
                    theme: Config.controlTheme
                    Layout.fillWidth: true
                    Layout.preferredHeight: root.actionHeight
                    implicitHeight: root.actionHeight
                    model: displayModel
                    textRole: "label"
                    valueRole: "id"
                    readonly property var displayModel: shownRoutes ?? root.routes
                    readonly property int observedIndex: displayModel.findIndex(route => route.id === root.observedRouteId)
                    currentIndex: observedIndex
                    displayText: root.routes.find(route => route.id === root.observedRouteId)?.label ?? qsTr("Select output")

                    // Bind the index to the list the user actually sees. Native
                    // activation can run just after the popup starts closing.
                    property var shownRoutes: null
                    property bool choicesInvalidated: false

                    function beginChoices() {
                        shownRoutes = root.routes;
                        choicesInvalidated = false;
                    }

                    function reconcileChoices() {
                        if (!shownRoutes || shownRoutes.every(old => root.routes.some(route => route.id === old.id)))
                            return;
                        choicesInvalidated = true;
                        popup.close();
                    }

                    function settleChoices() {
                        if (popup.visible)
                            return;
                        shownRoutes = null;
                        choicesInvalidated = false;
                        // Native ComboBox can select optimistically. The route
                        // remains observed until the backend reports a move.
                        currentIndex = Qt.binding(() => observedIndex);
                    }

                    Connections {
                        target: root
                        function onRoutesChanged() { outputSelector.reconcileChoices(); }
                    }

                    contentItem: Text {
                        leftPadding: root.horizontalPadding
                        rightPadding: 30
                        verticalAlignment: Text.AlignVCenter
                        text: outputSelector.displayText
                        textFormat: Text.PlainText
                        color: Config.styling.text0
                        font.pixelSize: 12
                        elide: Text.ElideRight
                    }

                    delegate: ItemDelegate {
                        required property int index
                        required property var modelData
                        width: outputSelector.width
                        Accessible.name: modelData.label
                        highlighted: outputSelector.highlightedIndex === index

                        SemanticRow {
                            anchors.fill: parent
                            anchors.leftMargin: root.horizontalPadding
                            anchors.rightMargin: root.horizontalPadding
                            group: SemanticRow.LabelAndAction

                            Icon {
                                Layout.preferredWidth: root.iconSize
                                Layout.preferredHeight: root.iconSize
                                iconName: modelData.isDefault ? "audio-card-symbolic" : "audio-speakers-symbolic"
                                color: modelData.isDefault ? Config.colors.blue : Config.styling.text0
                                implicitSize: root.iconSize
                            }

                            SemanticLabel {
                                Layout.fillWidth: true
                                text: modelData.label
                                textFormat: Text.PlainText
                                elide: Text.ElideRight
                            }

                            Text {
                                visible: modelData.isDefault
                                text: qsTr("Default")
                                color: Config.colors.blue
                                font.pixelSize: 11
                                font.bold: true
                            }
                        }

                        background: Rectangle {
                            color: outputSelector.highlightedIndex === index
                                ? Config.styling.bg4
                                : Config.styling.bg2
                        }
                    }

                    indicator: Item {
                        x: outputSelector.width - width - 8
                        y: (outputSelector.height - height) / 2
                        width: 16
                        height: 16

                        Icon {
                            anchors.fill: parent
                            iconName: outputSelector.popup.visible
                                ? "go-up-symbolic"
                                : "go-down-symbolic"
                            fallbackIconName: iconName
                            color: Config.styling.text1
                            implicitSize: 16
                        }
                    }

                    popup: Popup {
                        onAboutToShow: outputSelector.beginChoices()
                        onClosed: Qt.callLater(outputSelector.settleChoices)
                        y: outputSelector.height + 2
                        width: outputSelector.width
                        implicitHeight: Math.min(contentItem.implicitHeight + 2, 240)
                        padding: 1

                        contentItem: ListView {
                            clip: true
                            implicitHeight: contentHeight
                            model: outputSelector.popup.visible
                                ? outputSelector.delegateModel
                                : null
                            currentIndex: outputSelector.highlightedIndex
                            ScrollIndicator.vertical: ScrollIndicator {}
                        }

                        background: Rectangle {
                            color: Config.styling.bg2
                            radius: Config.styling.shapeRadius
                            border.width: 1
                            border.color: Config.styling.bg5
                        }
                    }

                    background: Rectangle {
                        color: Config.styling.bg3
                        radius: Config.styling.shapeRadius
                        border.width: 1
                        border.color: Config.styling.bg5
                    }

                    onActivated: function(index) {
                        const selected = displayModel[index];
                        if (!choicesInvalidated && selected && root.routes.some(route => route.id === selected.id))
                            root.outputRequested(selected.id);
                        Qt.callLater(settleChoices);
                    }
                }
            }
        }
    }
}
