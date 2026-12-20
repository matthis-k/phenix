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
    readonly property Model.LevelDomain keyboardBacklight: domain.keyboardBacklight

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
        visible: root.brightness.available || root.keyboardBacklight.available

        LabeledSlider {
            objectName: "energyBrightness"
            visible: root.brightness.available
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

        LabeledSlider {
            objectName: "energyKeyboardBacklight"
            visible: root.keyboardBacklight.available && !root.keyboardBacklight.toggle
            Layout.fillWidth: true
            label: root.keyboardBacklight.label
            iconName: root.keyboardBacklight.glyph
            fallbackIconName: root.keyboardBacklight.fallbackGlyph
            value: root.keyboardBacklight.value
            from: 0
            to: root.keyboardBacklight.maximum
            stepSize: 1
            unitSuffix: ""
            accentColor: root.keyboardBacklight.accent
            readingAvailable: root.keyboardBacklight.available
            commitOnRelease: root.keyboardBacklight.commitOnRelease
            onValueCommitted: value => root.keyboardBacklight.valueModified(value)
        }

        SemanticRow {
            objectName: "energyKeyboardBacklightToggleRow"
            visible: root.keyboardBacklight.available && root.keyboardBacklight.toggle
            Layout.fillWidth: true

            Icon {
                iconName: root.keyboardBacklight.glyph
                fallbackIconName: root.keyboardBacklight.fallbackGlyph
                color: root.keyboardBacklight.accent
                implicitSize: 16
            }

            SemanticLabel {
                text: root.keyboardBacklight.label
                role: SemanticLabel.Supporting
                Layout.fillWidth: true
            }

            DomainToggleSwitch {
                objectName: "energyKeyboardBacklightToggle"
                visible: root.keyboardBacklight.available && root.keyboardBacklight.toggle
                Accessible.name: root.keyboardBacklight.label
                accentColor: root.keyboardBacklight.accent
                observedChecked: root.keyboardBacklight.value > 0
                onChangeRequested: checked => root.keyboardBacklight.setEnabled(checked)
            }
        }
    }
}
