pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import qs.services
import "../../services/domains" as Model

StatusStrip {
    id: strip
    objectName: "statusIconGroup"
    required property Model.FeatureSet features
    required property DashboardDomain summary
    property var screenState

    readonly property var icons: features.added.filter(feature => feature.barIcon)
    readonly property var firstIcon: icons.find(feature => feature.barIconShown) ?? null

    Repeater {
        model: strip.icons
        Loader {
            required property Model.Feature modelData
            active: modelData.barIconShown
            visible: active
            sourceComponent: modelData.barIcon
            Layout.fillWidth: true
            Layout.fillHeight: true
            onLoaded: {
                item.screenState = Qt.binding(() => strip.screenState);
                item.indicatorStyle = Qt.binding(() => strip.effectiveStyle);
                item.leadingEdge = Qt.binding(() => !strip.joinsLeft && modelData === strip.firstIcon);
                item.stripRadius = Qt.binding(() => strip.radius);
            }
        }
    }

    OverviewIcon {
        iconColor: strip.summary.accent
        screenState: strip.screenState
        leadingEdge: !strip.joinsLeft && !strip.firstIcon
        trailingEdge: true
        stripRadius: strip.radius
        indicatorStyle: strip.effectiveStyle
    }
}
