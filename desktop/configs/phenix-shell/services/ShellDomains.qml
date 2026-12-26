pragma Singleton

import QtQuick
import qs.kernel
import qs.services
import "domains" as Model

// The live wiring. Domain types also accept native QML fixtures.
Model.FeatureSet {
    network: Model.NetworkDomain {
        backend: NetworkService
        interfaceBackend: NetworkInterfaces
        trafficBackend: Stats
        links: Shell.contributions("network.links")
    }
    added: Shell.contributions("features")
}
