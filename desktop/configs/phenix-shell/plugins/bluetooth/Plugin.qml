import QtQml
import qs.kernel
import "../../services/domains" as Model

ShellPlugin {
    slots: ({
        "features": [feature],
        "launcher.actions": [actions]
    })

    Model.Feature {
        id: feature
        domain: BluetoothDomain {
            id: model
            backend: BluetoothService
        }
        barIcon: Component { BluetoothIcon { domain: model } }
        page: Component { BluetoothPage { domain: model } }
    }

    BluetoothActions {
        id: actions
        bluetooth: model
    }
}
