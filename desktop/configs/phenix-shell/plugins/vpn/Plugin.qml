import QtQml
import qs.kernel

ShellPlugin {
    slots: ({
        "network.links": [domain],
        "launcher.actions": [actions]
    })

    VpnDomain {
        id: domain
        backend: VpnService
        cityLookupComponent: Component { VpnCityDirectory {} }
    }

    VpnActions {
        id: actions
        vpn: domain
    }
}
