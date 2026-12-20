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
            visible: root.keyboardBacklight.available && root.keyboardBacklight.maximum > 2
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

        SemanticColumn {
            objectName: "energyKeyboardBacklightLevels"
            visible: root.keyboardBacklight.available && root.keyboardBacklight.maximum === 2
            Layout.fillWidth: true

            SemanticRow {
                Icon {
                    iconName: root.keyboardBacklight.glyph
                    fallbackIconName: root.keyboardBacklight.fallbackGlyph
                    color: root.keyboardBacklight.accent
                    implicitSize: 16
                }

                SemanticLabel {
                    text: root.keyboardBacklight.label
                    role: SemanticLabel.Supporting
                }
            }

            ControlGroup {
                Layout.fillWidth: true

                Repeater {
                    model: [qsTr("Off"), qsTr("Low"), qsTr("High")]

                    delegate: ActionButton {
                        id: levelButton
                        required property int index
                        required property string modelData
                        objectName: `energyKeyboardBacklightLevel:${index}`
                        Layout.fillWidth: true
                        text: modelData
                        active: root.keyboardBacklight.value === index
                        accentColor: root.keyboardBacklight.accent
                        Accessible.role: Accessible.RadioButton
                        Accessible.checkable: true
                        Accessible.checked: active
                        accessibleName: qsTr("Set keyboard backlight to %1").arg(text)
                        onClicked: {
                            if (!levelButton.active)
                                root.keyboardBacklight.valueModified(levelButton.index);
                        }
                    }
                }
            }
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
