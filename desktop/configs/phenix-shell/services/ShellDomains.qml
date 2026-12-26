pragma Singleton

import QtQuick
import qs.kernel
import "domains" as Model

// The live wiring. Domain types also accept native QML fixtures.
Model.FeatureSet {
    added: Shell.contributions("features")
}
