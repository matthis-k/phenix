pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import "../../services/domains" as Model

import qs.services
import qs.components

DashboardPage {
    id: root
    required property Model.EnergyDomain domain
    readonly property Model.LevelDomain brightness: domain.brightness

    title: domain.pageTitle
    accentColor: domain.accent
    scrollable: true
    subtitle: domain.pageSubtitle

    DashboardSection {

        inheritedDetailed: root.detailed
        id: batterySection
        Layout.fillWidth: true
        title: qsTr("Battery and power")
        visible: root.domain.hasBattery
        showDetailToggle: true

        Battery {
            domain: root.domain
            Layout.fillWidth: true
            graphActive: root.visible
            showPowerModes: true
            showGraph: batterySection.detailed
        }
    }

    DashboardSection {

        inheritedDetailed: root.detailed
        Layout.fillWidth: true
        title: qsTr("Display")
        visible: root.brightness.available

        LabeledSlider {
            objectName: "energyBrightness"
            Layout.fillWidth: true
            label: root.brightness.label
            iconName: root.brightness.glyph
            fallbackIconName: root.brightness.fallbackGlyph
            value: root.brightness.value
            from: 0
            to: 100
            accentColor: root.brightness.accent
            readingAvailable: root.brightness.available
            commitOnRelease: root.brightness.commitOnRelease
            onValueCommitted: value => root.brightness.valueModified(value)
        }
    }
}
