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

    NetworkIcon {
        networkState: strip.features.network
        screenState: strip.screenState
        leadingEdge: !strip.joinsLeft
        stripRadius: strip.radius
        indicatorStyle: strip.effectiveStyle
    }

    Repeater {
        model: strip.features.added.filter(feature => feature.barIcon)
        Loader {
            required property Model.Feature modelData
            sourceComponent: modelData.barIcon
            Layout.fillWidth: true
            Layout.fillHeight: true
            onLoaded: {
                item.screenState = Qt.binding(() => strip.screenState);
                item.indicatorStyle = Qt.binding(() => strip.effectiveStyle);
            }
        }
    }

    AudioIcon        { domain: strip.features.audio; screenState: strip.screenState; indicatorStyle: strip.effectiveStyle }
    NotificationIcon { domain: strip.features.notifications; screenState: strip.screenState; indicatorStyle: strip.effectiveStyle }
    EnergyIcon       { domain: strip.features.energy; screenState: strip.screenState; indicatorStyle: strip.effectiveStyle }
    StatsIcon        { domain: strip.features.stats; screenState: strip.screenState; indicatorStyle: strip.effectiveStyle }

    OverviewIcon {
        iconColor: strip.summary.accent
        screenState: strip.screenState
        trailingEdge: true
        stripRadius: strip.radius
        indicatorStyle: strip.effectiveStyle
    }
}
