pragma Singleton
import QtQml

QtObject {
    id: root
    property string flavor: "mocha"
    property var palette: null
    property var toneRoles: ({})
    property var accentRoles: ({})
    property Tones tones: CatppuccinTones {
        flavor: root.flavor
        customPalette: root.palette
        toneRoles: root.toneRoles
        roleOverrides: root.accentRoles
    }
    property real baseRadius: 12
    property real spacingUnit: 4
    property string density: "standard"
    readonly property LayoutMetrics layout: LayoutMetrics {
        unit: root.spacingUnit
        density: root.density
    }
    readonly property ControlTheme controlTheme: ControlTheme {
        tones: root.tones
        unit: root.spacingUnit
        radius: root.baseRadius
        controlHeight: root.controlHeight
        layout: root.layout
    }
    property MotionPalette motion: MotionPalette {}
    property real joinThreshold: spacingUnit
    property real controlHeight: spacingUnit * 8
}
