pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import qs.components
import qs.services
import "../../../services/domains" as Model

OverviewTile {
    id: tile
    objectName: "quickSettingsAccent:" + domain.role

    required property DashboardDomain domain
    property Model.ToggleDomain toggle: null
    property bool navigationAvailable: true
    readonly property bool hasSwitch: toggle !== null
    signal openRequested(string page)
    signal toggleRequested(bool checked)

    SemanticRow {
        anchors.fill: parent
        group: SemanticRow.Compact

        DetailLink {
            label: tile.domain.label
            glyph: tile.domain.glyph
            fallbackGlyph: tile.domain.fallbackGlyph
            glyphColor: tile.domain.accent
            status: tile.domain.status
            marquee: tile.domain.marquee
            compactLayout: tile.compactLayout
            navigationAvailable: tile.navigationAvailable
            showChevron: !tile.hasSwitch
            toolTipText: tile.hasSwitch ? qsTr("Open %1 details").arg(tile.toggle.switchLabel) : ""
            onOpenRequested: tile.openRequested(tile.domain.page)
        }

        Loader {
            active: tile.hasSwitch
            visible: active
            Layout.preferredWidth: item?.implicitWidth ?? 0
            sourceComponent: DomainToggleSwitch {
                objectName: "quickSettingsSwitch:" + tile.domain.page
                observedChecked: tile.toggle.checked
                enabled: tile.toggle.switchAvailable
                accentColor: tile.domain.accent
                Accessible.name: tile.toggle.switchLabel
                onChangeRequested: requested => tile.toggleRequested(requested)
            }
        }
    }
}
