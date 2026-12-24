pragma Singleton
import QtQml

// Compatibility for the shared controls. New consumers configure PhenixConfig.
QtObject {
    property Tones tones: PhenixConfig.tones
    property real baseRadius: PhenixConfig.baseRadius
    property real spacingUnit: PhenixConfig.spacingUnit
}
