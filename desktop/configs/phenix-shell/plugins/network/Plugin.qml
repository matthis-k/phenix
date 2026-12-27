import QtQml
import qs.kernel
import qs.services
import "../../services/domains" as Model

ShellPlugin {
    slots: ({
        "features": [feature],
        "launcher.actions": [actions]
    })

    Model.Feature {
        id: feature
        domain: model.wifi
        tiles: [model.wifi].concat(model.links)
        barIcon: Component { NetworkIcon { networkState: model } }
        page: Component { NetworkPage { networkState: model } }
    }

    NetworkDomain {
        id: model
        backend: NetworkService
        interfaceBackend: NetworkInterfaces
        trafficBackend: Stats
        links: Shell.contributions("network.links")
    }

    NetworkSignIn {
        connectivity: model.connectivity
        networkName: model.wifi.connectedSsid
        waiting: model.links.find(link => link.checked && !link.connected)?.label ?? ""
    }

    NetworkActions {
        id: actions
        network: model
    }
}
