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
        domain: NotificationsDomain {
            id: model
            backend: NotificationCenter
        }
        barIcon: Component { NotificationIcon { domain: model } }
        page: Component { NotificationsPage { domain: model } }
    }

    NotificationActions {
        id: actions
        notifications: model
    }
}
