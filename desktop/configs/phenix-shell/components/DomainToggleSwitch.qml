import QtQuick
import "../style/Phenix/Style" as UI

DashboardToggleSwitch {
    id: control
    required property bool observedChecked
    signal changeRequested(bool requested)

    UI.ToggleIntent {
        button: control
        observed: control.observedChecked
        onChangeRequested: requested => control.changeRequested(requested)
    }
}
