pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import QtQml

import qs.services
import qs.components

DashboardPage {
    id: root
    readonly property int mediaPlayerCount: MediaPlayback.players.length
    readonly property var activePlayer: MediaPlayback.primary


    title: qsTr("Quick Settings")
    // Normal dashboards fit without scrolling. Still let keyboard and pointer users
    // reach every action if the viewport is unusually short or text needs more room.
    scrollable: dashboardHeight > 0 && implicitHeight > dashboardHeight

    readonly property real dashboardHeight: root.Window.window ? root.Window.window.height : 0
    readonly property bool compact: dashboardHeight > 0 && dashboardHeight < 600
    readonly property int tileInset: compact ? Config.spacing.textPair : Config.spacing.rowInset
    readonly property int tileHeight: Config.controlMetrics.hitHeight + (compact ? Config.spacing.md : Config.spacing.lg)
    pagePadding: compact ? Config.spacing.launcherInset : Config.spacing.panelInset
    sectionSpacing: compact ? Config.spacing.inlineGap : -1

    property var screenState: null

    function openDetails(tab) {
        if (screenState)
            screenState.openDashboard(tab);
    }

    readonly property string connectionSummary: {
        if (NetworkService.hasWiredConnection)
            return qsTr("%1 connected").arg(NetworkService.wiredDeviceName);
        if (NetworkService.connectedSsid)
            return NetworkService.connectedSsid;
        return NetworkService.wifiEnabled ? qsTr("Not connected") : qsTr("Off");
    }

    readonly property string bluetoothSummary: {
        if (!BluetoothService.available)
            return qsTr("Unavailable");
        if (!BluetoothService.enabled)
            return qsTr("Off");
        return BluetoothService.connectedCount > 0
            ? qsTr("%1 connected").arg(BluetoothService.connectedCount)
            : qsTr("On");
    }

    readonly property string vpnSummary: VpnService.connected && VpnService.location
        ? VpnService.location : VpnService.statusText

    // The title opens the full page; trailing widgets affect the current state.
    // These are sibling focus targets, not a clickable container around a switch.
    component DetailLink: ActionButton {
        id: link

        required property string label
        required property string targetTab
        property string status: ""
        property string glyph: ""
        property string fallbackGlyph: "dialog-warning-symbolic"
        property bool showChevron: true
        property color glyphColor: Config.styling.text1

        Layout.fillWidth: true
        Layout.fillHeight: true
        Layout.minimumWidth: 0
        implicitHeight: Config.controlMetrics.hitHeight + (root.compact ? Config.spacing.xxs : Config.spacing.sm)
        enabled: root.screenState !== null
        backgroundColor: "transparent"
        pressedBackgroundColor: Config.styling.bg4
        highlightThickness: 0
        accessibleName: qsTr("Open %1 details").arg(link.label)
        accessibleDescription: link.status
        onClicked: root.openDetails(link.targetTab)

        contentItem: SemanticRow {
            gapOverride: link.showChevron ? Config.spacing.inlineGap : Config.spacing.textPair
            Icon {
                visible: link.glyph !== ""
                iconName: link.glyph
                fallbackIconName: link.fallbackGlyph
                color: link.glyphColor
                implicitSize: 16
                Layout.preferredWidth: 16
                Layout.preferredHeight: 16
                Layout.alignment: Qt.AlignVCenter
            }

            SemanticColumn {
                group: SemanticColumn.TextPair
                gapOverride: 0
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                Text {
                    Layout.fillWidth: true
                    text: link.label
                    color: Config.styling.text0
                    font.pixelSize: 13
                    font.bold: true
                    elide: Text.ElideRight
                }
                Text {
                    Layout.fillWidth: true
                    visible: text !== ""
                    text: link.status
                    color: Config.styling.text2
                    font.pixelSize: 11
                    elide: Text.ElideRight
                }
            }

            Icon {
                visible: link.showChevron
                iconName: "go-next-symbolic"
                fallbackIconName: "go-next-symbolic"
                color: link.hovered || link.visualFocus ? Config.styling.primaryAccent : Config.styling.text1
                implicitSize: 12
                Layout.preferredWidth: 12
                Layout.preferredHeight: 12
            }
        }
    }

    component Tile: Rectangle {
        color: Config.styling.bg1
        radius: Config.styling.shapeRadius
        Layout.fillWidth: true
        Layout.minimumWidth: 0
        implicitHeight: root.tileHeight
    }

    component ToggleTile: Tile {
        id: tile

        required property string label
        required property string targetTab
        required property string glyph
        property string fallbackGlyph: "dialog-warning-symbolic"
        property string status: ""
        property string switchLabel: label
        property color glyphColor: Config.styling.text1
        property bool checked: false
        property bool switchAvailable: true
        signal toggleRequested(bool checked)

        SemanticRow {
            anchors.fill: parent
            anchors.margins: root.tileInset
            gapOverride: Config.spacing.textPair

            DetailLink {
                label: tile.label
                targetTab: tile.targetTab
                glyph: tile.glyph
                fallbackGlyph: tile.fallbackGlyph
                glyphColor: tile.glyphColor
                status: tile.status
                showChevron: false
                toolTipText: qsTr("Open %1 details").arg(tile.switchLabel)
            }

            DashboardToggleSwitch {
                objectName: "quickSettingsSwitch:" + tile.targetTab
                checked: tile.checked
                enabled: tile.switchAvailable
                accentColor: tile.glyphColor
                Accessible.name: tile.switchLabel
                Layout.preferredWidth: implicitWidth
                onToggled: tile.toggleRequested(checked)
            }
        }
    }

    component LevelRow: Tile {
        id: level
        objectName: "quickSettingsLevel:" + targetTab

        required property string label
        required property string targetTab
        required property string glyph
        property string fallbackGlyph: "dialog-warning-symbolic"
        property color glyphColor: Config.styling.text1
        property bool readingAvailable: true
        readonly property bool sliderAvailable: readingAvailable && !muted
        property bool hasMuteControl: false
        property bool muteAvailable: false
        property bool commitOnRelease: false
        property bool muted: false
        property real value: 0
        signal valueModified(real value)
        signal muteRequested

        SemanticRow {
            anchors.fill: parent
            anchors.margins: root.tileInset

            Item {
                Layout.preferredWidth: Config.controlMetrics.hitHeight
                Layout.preferredHeight: Config.controlMetrics.hitHeight

                DashboardIconButton {
                    id: muteButton
                    objectName: "quickSettingsMute"
                    anchors.fill: parent
                    visible: level.hasMuteControl
                    enabled: level.muteAvailable
                    iconName: level.glyph
                    fallbackIconName: "audio-volume-high-symbolic"
                    iconColor: level.glyphColor
                    backgroundColor: "transparent"
                    accessibleName: level.muted ? qsTr("Unmute output") : qsTr("Mute output")
                    toolTipText: accessibleName
                    onClicked: level.muteRequested()
                }

                Icon {
                    anchors.fill: parent
                    visible: !level.hasMuteControl
                    iconName: level.glyph
                    fallbackIconName: level.fallbackGlyph
                    color: level.glyphColor
                    implicitSize: 16
                }
            }

            DetailLink {
                label: level.label
                targetTab: level.targetTab
                Layout.minimumWidth: 89
                Layout.preferredWidth: 89
                Layout.maximumWidth: 89
            }

            StyledSlider {
                id: slider
                objectName: "quickSettingsSlider:" + level.targetTab
                property bool changedDuringDrag: false
                Layout.fillWidth: true
                enabled: level.sliderAvailable
                Accessible.name: level.label
                from: 0
                to: 100
                stepSize: 1
                accentColor: level.muted ? Config.styling.critical : Config.styling.primaryAccent

                Binding {
                    target: slider
                    property: "value"
                    value: level.value
                    when: !slider.pressed && !slider.changedDuringDrag
                }

                onMoved: {
                    if (level.commitOnRelease && pressed)
                        changedDuringDrag = true;
                    else
                        level.valueModified(value);
                }

                onPressedChanged: {
                    if (!pressed && changedDuringDrag) {
                        level.valueModified(value);
                        changedDuringDrag = false;
                    }
                }
            }

            SliderValueEntry {
                objectName: "quickSettingsValue:" + level.targetTab
                Layout.preferredWidth: 36
                enabled: level.sliderAvailable
                slider: slider
                displayText: level.readingAvailable ? qsTr("%1%").arg(Math.round(level.muted ? level.value : slider.value)) : "–"
                ink: level.sliderAvailable ? Config.styling.text1 : Config.styling.text2
                onValueEntered: value => level.valueModified(value)
            }


        }
    }

    component StatusTile: Tile {
        id: statusTile

        required property string label
        required property string targetTab
        required property string glyph
        property string fallbackGlyph: "dialog-warning-symbolic"
        required property string status
        property color glyphColor: Config.styling.text1

        DetailLink {
            anchors.fill: parent
            anchors.margins: root.tileInset
            label: statusTile.label
            targetTab: statusTile.targetTab
            glyph: statusTile.glyph
            fallbackGlyph: statusTile.fallbackGlyph
            glyphColor: statusTile.glyphColor
            status: statusTile.status
        }
    }

    SemanticColumn {
        Layout.fillWidth: true

        LevelRow {
            label: qsTr("Volume")
            targetTab: "audio"
            glyph: AudioService.outputIconName
            glyphColor: AudioService.outputIconColor
            value: AudioService.outputVolume
            muted: AudioService.outputMuted
            readingAvailable: !!AudioService.defaultSink?.audio
            hasMuteControl: true
            muteAvailable: readingAvailable
            onValueModified: value => AudioService.setOutputVolume(value)
            onMuteRequested: AudioService.toggleOutputMute()
        }

        MediaPlayerCard {
            objectName: "quickSettingsNowPlaying"
            Layout.fillWidth: true
            implicitHeight: root.tileHeight
            compact: true
            player: MediaPlayback.primary
            extraPlayers: Math.max(0, MediaPlayback.players.length - 1)
            monitoring: root.visible
            onDetailsRequested: root.openDetails("audio")
        }

        LevelRow {
            visible: Brightness.available
            label: qsTr("Brightness")
            targetTab: "energy"
            glyph: Brightness.iconName
            fallbackGlyph: "display-brightness-symbolic"
            glyphColor: Brightness.percent > 0 ? Config.colors.yellow : Config.styling.text1
            value: Brightness.percent
            commitOnRelease: true
            onValueModified: value => Brightness.setPercent(value)
        }
    }

    GridLayout {
        Layout.fillWidth: true
        columns: 2
        columnSpacing: Config.spacing.inlineGap
        rowSpacing: Config.spacing.inlineGap
        uniformCellWidths: true

        ToggleTile {
            label: qsTr("Wi-Fi")
            targetTab: "wifi"
            glyph: NetworkService.wifiEnabled ? "network-wireless-symbolic" : "network-wireless-offline-symbolic"
            glyphColor: NetworkService.connected ? Config.styling.good
                : NetworkService.wifiEnabled ? Config.styling.warning : Config.styling.text1
            status: root.connectionSummary
            checked: NetworkService.wifiEnabled
            switchAvailable: NetworkService.wifiHardwareEnabled
            onToggleRequested: checked => NetworkService.setWifiEnabled(checked)
        }

        ToggleTile {
            label: qsTr("VPN")
            targetTab: "wifi"
            glyph: VpnService.iconName
            glyphColor: VpnService.iconColor
            status: root.vpnSummary
            switchAvailable: VpnService.available && (VpnService.managed || !VpnService.connecting)
            checked: VpnService.requested
            onToggleRequested: checked => checked ? VpnService.connect(null) : VpnService.disconnect()
        }

        ToggleTile {
            label: qsTr("Bluetooth")
            targetTab: "bluetooth"
            glyph: BluetoothService.enabled ? "bluetooth-symbolic" : "bluetooth-disabled-symbolic"
            glyphColor: BluetoothService.enabled ? Config.styling.bluetooth : Config.styling.text1
            status: root.bluetoothSummary
            checked: BluetoothService.enabled
            switchAvailable: BluetoothService.available
            onToggleRequested: checked => BluetoothService.setEnabled(checked)
        }

        ToggleTile {
            label: qsTr("DND")
            switchLabel: qsTr("Do Not Disturb")
            targetTab: "notifications"
            glyph: NotificationCenter.doNotDisturbEnabled ? "notifications-disabled-symbolic" : "notifications-symbolic"
            fallbackGlyph: "preferences-system-notifications-symbolic"
            glyphColor: NotificationCenter.hasCritical ? Config.styling.critical
                : NotificationCenter.doNotDisturbEnabled ? Config.colors.mauve
                : NotificationCenter.count > 0 ? Config.colors.lavender : Config.styling.text1
            status: qsTr("%1 unread").arg(NotificationCenter.count)
            checked: NotificationCenter.doNotDisturbEnabled
            onToggleRequested: checked => NotificationCenter.setDoNotDisturb(checked)
        }
    }

    GridLayout {
        Layout.fillWidth: true
        columns: 2
        columnSpacing: Config.spacing.inlineGap
        rowSpacing: Config.spacing.inlineGap
        uniformCellWidths: true

        StatusTile {
            label: qsTr("Power")
            targetTab: "energy"
            glyph: PowerService.iconName
            fallbackGlyph: "battery-symbolic"
            glyphColor: PowerService.hasBattery ? PowerService.iconColor : Config.styling.text1
            status: PowerService.hasBattery
                ? qsTr("%1% · %2").arg(PowerService.batteryPercent).arg(PowerService.profileLabel(PowerService.profile))
                : PowerService.profileLabel(PowerService.profile)
        }

        StatusTile {
            label: qsTr("System")
            targetTab: "stats"
            glyph: Stats.iconName
            fallbackGlyph: "preferences-system-symbolic"
            glyphColor: Stats.state === "normal" ? Config.styling.primaryAccent : Stats.iconColor
            status: Stats.statusText
        }
    }

    function sessionActionLayout() {
        return sessionActions.actionLayout();
    }

    SessionActionsGrid {
        id: sessionActions
        Layout.fillWidth: true
    }
}
