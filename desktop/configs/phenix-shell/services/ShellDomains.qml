pragma Singleton

import QtQuick
import qs.services
import "domains" as Model

// The live wiring. Domain types also accept native QML fixtures.
Model.FeatureSet {
    network: Model.NetworkDomain {
        backend: NetworkService
        interfaceBackend: NetworkInterfaces
        vpn: Model.VpnDomain {
            page: "wifi"
            backend: VpnService
            cityLookupComponent: Component { VpnCityDirectory {} }
        }
    }
    bluetooth: Model.BluetoothDomain { backend: BluetoothService }
    notifications: Model.NotificationsDomain { backend: NotificationCenter }
    audio: Model.AudioDomain {
        audioBackend: AudioService
        mediaBackend: MediaPlayback
    }
    energy: Model.EnergyDomain {
        powerBackend: PowerService
        brightnessBackend: Brightness
        keyboardBacklightBackend: KeyboardBacklight
        historyBackend: Stats
    }
    stats: Model.StatsDomain { backend: Stats }
}
