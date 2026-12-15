pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import "../../services/domains" as Model

import qs.services
import qs.components

SemanticColumn {
    id: root
    required property Model.EnergyDomain domain

    property bool showPowerModes: true
    property bool showGraph: true
    property bool graphActive: true
    property bool compact: false
    property bool navigationEnabled: false
    property string navigationLabel: qsTr("Open power and display details")
    readonly property bool hasBattery: root.domain.hasBattery
    readonly property color stateColor: root.domain.batteryAccent

    signal navigationRequested

    readonly property string batteryDetail: root.domain.batteryDetail

    function batteryGraphSeries() {
        return root.domain.batteryHistory().map(series => Object.assign({}, series, {
            color: root.stateColor
        }));
    }

    implicitWidth: 320
    width: parent ? parent.width : implicitWidth

    component SummaryBlock: SemanticColumn {
        Layout.fillWidth: true
        group: SemanticColumn.TextPair

        SemanticRow {
            Layout.fillWidth: true
            group: SemanticRow.Spacious

            Icon {
                objectName: "powerDetailBatteryIcon"

                iconName: root.domain.glyph
                color: root.stateColor
                implicitSize: 20
                Layout.preferredWidth: 24
                Layout.preferredHeight: 24
            }

            SemanticLabel {
                role: SemanticLabel.Heading
                text: root.domain.hasBattery
                    ? qsTr("Charge level")
                    : qsTr("Battery unavailable")
            }

            Item { Layout.fillWidth: true }

            Text {
                visible: root.domain.hasBattery
                text: `${root.domain.batteryPercent}%`
                color: root.stateColor
                font.pixelSize: 18
                font.bold: true
            }
        }

        SemanticLabel {
            role: SemanticLabel.Caption
            Layout.fillWidth: true
            visible: text !== ""
            text: root.batteryDetail
        }
    }

    component PowerModesBlock: SemanticColumn {
        Layout.fillWidth: true

        Text {
            Layout.fillWidth: true
            text: qsTr("Power profile")
            color: Config.styling.text1
            font.pixelSize: 13
            font.bold: true
        }

        ProfileButtons {
            Layout.fillWidth: true
        }
    }

    component ProfileButtons: ControlGroup {
        id: profileButtons

        property bool iconsOnly: false

        Repeater {
            model: root.domain.profiles

            delegate: ActionButton {
                id: profileButton

                required property var modelData
                readonly property bool selected: String(modelData) === String(root.domain.profile)

                Layout.fillWidth: true
                Layout.minimumWidth: profileButtons.iconsOnly ? 32 : 0
                Layout.maximumWidth: profileButtons.iconsOnly ? 38 : 16777215
                Layout.minimumHeight: profileButtons.iconsOnly ? 32 : 36
                active: selected
                accentColor: root.domain.profileColor(modelData)
                backgroundColor: selected
                    ? root.domain.profileColor(modelData)
                    : Config.styling.bg3
                accessibleName: qsTr("Use %1 power profile").arg(root.domain.profileLabel(modelData))
                toolTipText: profileButtons.iconsOnly ? accessibleName : ""
                onClicked: {
                    if (!selected)
                        root.domain.setProfile(modelData);
                }

                contentItem: Item {
                    Icon {
                        visible: profileButtons.iconsOnly
                        anchors.centerIn: parent
                        iconName: root.domain.profileIconName(profileButton.modelData)
                        fallbackIconName: iconName
                        color: profileButton.selected
                            ? Config.styling.textOnAccent
                            : root.domain.profileColor(profileButton.modelData)
                        implicitSize: 17
                    }

                    Text {
                        visible: !profileButtons.iconsOnly
                        anchors.fill: parent
                        text: root.domain.profileLabel(profileButton.modelData)
                        color: profileButton.selected
                            ? Config.styling.textOnAccent
                            : Config.styling.text0
                        font.pixelSize: 12
                        font.bold: true
                        horizontalAlignment: Text.AlignHCenter
                        verticalAlignment: Text.AlignVCenter
                        elide: Text.ElideRight
                    }
                }
            }
        }
    }

    component CompactBlock: SemanticRow {
        Layout.fillWidth: true

        Icon {

            iconName: root.domain.glyph
            fallbackIconName: "battery-missing-symbolic"
            color: root.stateColor
            implicitSize: 20
            Layout.alignment: Qt.AlignVCenter
        }

        SemanticColumn {
            Layout.fillWidth: true
            group: SemanticColumn.Flush

            Text {
                Layout.fillWidth: true
                text: qsTr("Battery %1%").arg(root.domain.batteryPercent)
                color: root.stateColor
                font.pixelSize: 14
                font.bold: true
                elide: Text.ElideRight
            }

            SemanticLabel {
                role: SemanticLabel.Caption
                Layout.fillWidth: true
                visible: root.batteryDetail !== ""
                text: root.batteryDetail
                elide: Text.ElideRight
            }
        }

        ProfileButtons {
            visible: root.showPowerModes
            iconsOnly: true
            Layout.alignment: Qt.AlignVCenter
        }

        DashboardIconButton {
            visible: root.navigationEnabled
            Layout.preferredWidth: 28
            Layout.preferredHeight: 28
            Layout.alignment: Qt.AlignVCenter
            iconName: "go-next-symbolic"
            fallbackIconName: iconName
            iconColor: hovered ? Config.styling.secondaryAccent : Config.styling.text1
            backgroundColor: hovered ? Config.styling.bg3 : "transparent"
            accessibleName: root.navigationLabel
            onClicked: root.navigationRequested()
        }
    }

    CompactBlock {
        Layout.fillWidth: true
        visible: root.compact && root.hasBattery
    }

    SummaryBlock {
        Layout.fillWidth: true
        visible: !root.compact && root.hasBattery
    }

    Rectangle {
        Layout.fillWidth: true
        visible: !root.compact && root.showPowerModes && root.hasBattery
        implicitHeight: 1
        color: Config.styling.bg3
    }

    PowerModesBlock {
        Layout.fillWidth: true
        visible: !root.compact && root.showPowerModes && root.hasBattery
    }

    Rectangle {
        Layout.fillWidth: true
        visible: !root.compact && root.showGraph && root.hasBattery
        implicitHeight: 1
        color: Config.styling.bg3
    }

    SemanticColumn {
        Layout.fillWidth: true
        visible: !root.compact && root.showGraph && root.hasBattery

        Text {
            Layout.fillWidth: true
            text: qsTr("Battery history (5h)")
            color: Config.styling.text1
            font.pixelSize: 14
            font.bold: true
        }

        GraphView {
            active: root.graphActive && root.showGraph
            yMin: 0
            yMax: 100
            xWindow: 18000000
            xMarkerInterval: 3600000
            xMarkerLabel: (x, view) => x < view.maxX
                ? qsTr("%1h").arg(Math.round((view.maxX - x) / 3600000))
                : ""
            showHistoryState: true
            historyAvailable: root.hasBattery
            graphs: root.batteryGraphSeries()
            Layout.fillWidth: true
            Layout.preferredHeight: 160
            Layout.minimumHeight: 120
        }
    }
}
