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
        domain: AudioDomain {
            id: model
            audioBackend: AudioService
            mediaBackend: MediaPlayback
        }
        barIcon: Component { AudioIcon { domain: model } }
        page: Component { AudioPage { domain: model } }
        overview: Component { AudioOverview { domain: model } }
    }

    AudioActions {
        id: actions
        audio: model
    }
}
