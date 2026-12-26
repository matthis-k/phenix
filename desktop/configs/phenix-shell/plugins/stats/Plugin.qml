import QtQml
import qs.kernel
import qs.services
import "../../services/domains" as Model

ShellPlugin {
    slots: ({
        "features": [feature]
    })

    Model.Feature {
        id: feature
        domain: StatsDomain {
            id: model
            backend: Stats
        }
        barIcon: Component { StatsIcon { domain: model } }
        page: Component { StatsPage { domain: model } }
    }
}
