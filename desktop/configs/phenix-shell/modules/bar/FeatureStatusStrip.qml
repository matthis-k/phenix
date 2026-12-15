pragma ComponentBehavior: Bound

import QtQuick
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
        leadingEdge: true
        stripRadius: strip.capRadius
        joinsPanel: strip.joinsPanel
        indicatorStyle: strip.effectiveStyle
    }

    BluetoothIcon    { domain: strip.features.bluetooth; screenState: strip.screenState; indicatorStyle: strip.effectiveStyle }
    AudioIcon        { domain: strip.features.audio; screenState: strip.screenState; indicatorStyle: strip.effectiveStyle }
    NotificationIcon { domain: strip.features.notifications; screenState: strip.screenState; indicatorStyle: strip.effectiveStyle }
    EnergyIcon       { domain: strip.features.energy; screenState: strip.screenState; indicatorStyle: strip.effectiveStyle }
    StatsIcon        { domain: strip.features.stats; screenState: strip.screenState; indicatorStyle: strip.effectiveStyle }

    OverviewIcon {
        iconColor: strip.summary.accent
        screenState: strip.screenState
        trailingEdge: true
        stripRadius: strip.capRadius
        joinsPanel: strip.joinsPanel
        indicatorStyle: strip.effectiveStyle
    }
}
