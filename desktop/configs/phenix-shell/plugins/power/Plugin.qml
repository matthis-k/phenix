import QtQml
import qs.kernel
import qs.services
import "../../services/domains" as Model

ShellPlugin {
    slots: ({
        "features": [feature],
        "launcher.actions": [brightnessActions, powerActions]
    })

    Model.Feature {
        id: feature
        domain: EnergyDomain {
            id: model
            powerBackend: PowerService
            brightnessBackend: Brightness
            keyboardBacklightBackend: KeyboardBacklight
            historyBackend: Stats
        }
        barIcon: Component { EnergyIcon { domain: model } }
        barIconShown: model.hasBattery
        page: Component { EnergyPage { domain: model } }
        overview: Component { PowerOverview { domain: model.brightness } }
        overviewShown: model.brightness.available
    }

    BrightnessActions {
        id: brightnessActions
        brightness: model.brightness
    }

    PowerActions {
        id: powerActions
        energy: model
    }
}
