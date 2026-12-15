import QtQml

// One instance per engine, at the application boundary. Reading a file or
// storing preferences is deliberately outside this portable type.
QtObject {
    id: profile

    required property Tones tones
    required property MotionPalette motion
    property real radius: 12
    property int unit: 4
    property int controlHeight: 28
    property string density: "standard"

    readonly property Binding toneBinding: Binding {
        target: PhenixConfig
        property: "tones"
        value: profile.tones
    }
    readonly property Binding motionBinding: Binding {
        target: PhenixConfig
        property: "motion"
        value: profile.motion
    }
    readonly property Binding radiusBinding: Binding {
        target: PhenixConfig
        property: "baseRadius"
        value: profile.radius
    }
    readonly property Binding unitBinding: Binding {
        target: PhenixConfig
        property: "spacingUnit"
        value: profile.unit
    }
    readonly property Binding heightBinding: Binding {
        target: PhenixConfig
        property: "controlHeight"
        value: profile.controlHeight
    }
    readonly property Binding densityBinding: Binding {
        target: PhenixConfig
        property: "density"
        value: profile.density
    }
}
