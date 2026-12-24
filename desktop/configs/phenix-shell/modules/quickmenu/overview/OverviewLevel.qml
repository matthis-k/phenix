pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import qs.services
import qs.components
import "../../../services/domains" as Model

OverviewTile {
    id: level
    objectName: "quickSettingsLevel:" + domain.page

    required property Model.LevelDomain domain
    property bool navigationAvailable: true
    // Brightness hides the whole row when unavailable. The audio control
    // stays in place and shows a missing reading when no sink exists.
    property bool readingAvailable: domain.available
    signal openRequested(string page)
    signal muteRequested()
    signal valueRequested(real value)
    readonly property bool sliderAvailable: readingAvailable && !domain.muted

    SemanticRow {
        anchors.fill: parent

        Item {
            Layout.preferredWidth: Config.controlMetrics.hitHeight
            Layout.preferredHeight: Config.controlMetrics.hitHeight

            DashboardIconButton {
                id: muteButton
                enclosingSurface: level
                objectName: "quickSettingsMute"
                anchors.fill: parent
                visible: level.domain.hasMuteControl
                enabled: level.domain.available
                iconName: level.domain.glyph
                fallbackIconName: "audio-volume-high-symbolic"
                iconColor: level.domain.accent
                accentColor: level.domain.accent
                backgroundColor: "transparent"
                accessibleName: level.domain.muted ? qsTr("Unmute output") : qsTr("Mute output")
                toolTipText: accessibleName
                onClicked: level.muteRequested()
            }

            Icon {
                anchors.fill: parent
                visible: !level.domain.hasMuteControl
                iconName: level.domain.glyph
                fallbackIconName: level.domain.fallbackGlyph
                color: level.domain.accent
                implicitSize: 16
            }
        }

        DetailLink {
            label: level.domain.label
            status: level.domain.status
            compactLayout: level.compactLayout
            navigationAvailable: level.navigationAvailable
            onOpenRequested: level.openRequested(level.domain.page)
            padding: 0
            glyphColor: level.domain.accent
            Layout.minimumWidth: Layout.preferredWidth
            Layout.preferredWidth: 104
            Layout.maximumWidth: Layout.preferredWidth
        }

        LevelSlider {
            id: slider
            objectName: "quickSettingsSlider:" + level.domain.page
            Layout.fillWidth: true
            enabled: level.sliderAvailable
            Accessible.name: level.domain.label
            from: 0
            to: 100
            stepSize: 1
            accentColor: level.domain.accent
            subdued: level.domain.muted
            setPoint: level.domain.value
            adjustmentTarget: level.domain.adjustmentTarget
            commitOnRelease: level.domain.commitOnRelease
            onCommitted: value => level.valueRequested(value)
        }

        LevelValueEntry {
            objectName: "quickSettingsValue:" + level.domain.page
            minimumValueWidth: 36
            readingAvailable: level.readingAvailable
            slider: slider
            muted: level.domain.muted
            accentColor: level.domain.accent
        }

    }
}
